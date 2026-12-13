//! Cooklang parser and writer.
//!
//! Supports the Cooklang core spec plus a few widely used extensions:
//!
//! * YAML front matter (`---` ... `---`) and legacy `>> key: value` metadata
//! * ingredients `@name`, `@multi word{qty%unit}`, preparation note `@onion{1}(diced)`
//! * modifiers `@?optional`, `@-hidden`, `@&reference`, `@+new` (kept, mostly ignored)
//! * fixed (non-scaling) quantities `@salt{=1%TL}`
//! * cookware `#pan` / `#large pot{}`, timers `~{10%min}` / `~rest{1%h}`
//! * sections `= Teig` and notes `> Tipp ...`
//! * line comments `-- ...` and block comments `[- ... -]`
//! * German decimal comma, fractions (`1/2`, `1 1/2`, `½`) and ranges (`2-3`)
//! * `{200 g}` (space instead of `%`) is accepted on input for imported text
//!
//! Every parsed inline item carries `start`/`end` offsets (in characters) into the raw block
//! text, so the editor can replace a single ingredient token in place.

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::py;

pub type Meta = Map<String, Value>;

#[derive(Debug, Clone, PartialEq)]
pub struct CooklangError(pub String);

impl std::fmt::Display for CooklangError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CooklangError {}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid regex")
}

// ---------------------------------------------------------------- YAML

/// `yaml.safe_load` into a JSON value (mapping keys become strings).
pub use crate::yaml::load as load_yaml;

// ---------------------------------------------------------------- amounts

fn unicode_fraction(c: char) -> Option<f64> {
    Some(match c {
        '½' => 0.5,
        '⅓' => 1.0 / 3.0,
        '⅔' => 2.0 / 3.0,
        '¼' => 0.25,
        '¾' => 0.75,
        '⅕' => 0.2,
        '⅛' => 0.125,
        '⅜' => 0.375,
        '⅝' => 0.625,
        '⅞' => 0.875,
        _ => return None,
    })
}

const NUM: &str = r"(?:[0-9]+(?:[.,][0-9]+)?)";

static FRACTION: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:([0-9]+)\s+)?([0-9]+)\s*/\s*([0-9]+)$"));
static NUMBER: LazyLock<Regex> = LazyLock::new(|| re(&format!("^{NUM}$")));
static RANGE: LazyLock<Regex> = LazyLock::new(|| re(r"^(.+?)\s*[-–]\s*(.+)$"));
static QTY_WITH_SPACE: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"^((?:[0-9]+\s+)?[0-9]+\s*/\s*[0-9]+|{NUM}[½⅓⅔¼¾]?|[½⅓⅔¼¾]|{NUM}\s*[-–]\s*{NUM})\s+(\S.*)$"))
});

fn num(s: &str) -> f64 {
    s.replace(',', ".").parse().unwrap_or(f64::NAN)
}

fn parse_single(s: &str) -> Option<f64> {
    let mut s = s.trim();
    if s.is_empty() {
        return None;
    }
    let mut total = 0.0;
    // trailing unicode fraction, e.g. "1½" or "½"
    if let Some(frac) = s.chars().next_back().and_then(unicode_fraction) {
        total += frac;
        s = s[..s.len() - s.chars().next_back().map_or(0, char::len_utf8)].trim();
        if s.is_empty() {
            return Some(total);
        }
    }
    if let Some(m) = FRACTION.captures(s) {
        let whole = m.get(1).map_or(0.0, |g| num(g.as_str()));
        let den = num(&m[3]);
        if den == 0.0 {
            return None;
        }
        return Some(total + whole + num(&m[2]) / den);
    }
    if NUMBER.is_match(s) {
        return Some(total + num(s));
    }
    None
}

/// Parse an amount into `(min, max)`. Non-numeric text gives `(None, None)`.
///
/// A single value has `max = None`; a range "2-3" gives `(2, 3)`.
pub fn parse_amount(text: &str) -> (Option<f64>, Option<f64>) {
    let text = text.trim();
    if text.is_empty() {
        return (None, None);
    }
    if let Some(m) = RANGE.captures(text)
        && let (Some(lo), Some(hi)) = (parse_single(&m[1]), parse_single(&m[2]))
    {
        return (Some(lo), Some(hi));
    }
    (parse_single(text), None)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Quantity {
    pub amount: Option<f64>,
    pub amount_max: Option<f64>,
    pub amount_text: String,
    pub unit: String,
    pub fixed: bool,
}

/// Parse the content of `{...}` into amount, unit and flags.
pub fn parse_quantity(raw: &str) -> Quantity {
    let mut raw = raw.trim();
    let fixed = raw.starts_with('=');
    if fixed {
        raw = raw[1..].trim();
    }
    let (amount_text, unit) = if let Some((a, u)) = raw.split_once('%') {
        (a, u)
    } else if let Some(m) = QTY_WITH_SPACE.captures(raw) {
        (m.get(1).unwrap().as_str(), m.get(2).unwrap().as_str())
    } else {
        (raw, "")
    };
    let (amount_text, unit) = (amount_text.trim(), unit.trim());
    let (amount, amount_max) = parse_amount(amount_text);
    Quantity { amount, amount_max, amount_text: amount_text.into(), unit: unit.into(), fixed }
}

// ---------------------------------------------------------------- inline tokens

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ingredient {
    pub name: String,
    pub amount: Option<f64>,
    pub amount_max: Option<f64>,
    pub amount_text: String,
    pub unit: String,
    pub fixed: bool,
    pub note: String,
    pub optional: bool,
    pub hidden: bool,
    pub reference: bool,
    pub start: usize,
    pub end: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantity: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Timer {
    pub name: String,
    pub amount: Option<f64>,
    pub amount_max: Option<f64>,
    pub amount_text: String,
    pub unit: String,
    pub start: usize,
    pub end: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantity: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Item {
    Text { value: String },
    Ingredient(Ingredient),
    Cookware { name: String, note: String, start: usize, end: usize },
    Timer(Timer),
}

// The lookbehind `(?<![\w@#~])` of the original pattern is checked in code (see `parse_step`).
static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?:(?P<kind>[@#])(?P<mods>[&?+\-]*)",
        r"(?:(?P<mname>[^\s@#~{}][^@#~{}\n]*?)\{(?P<mq>[^}]*)\}|(?P<sname>[\p{L}\p{N}_]+(?:-[\p{L}\p{N}_]+)*))",
        r"|~(?P<tname>[^\s@#~{}][^@#~{}\n]*?)?\{(?P<tq>[^}]*)\})",
        r"(?:\((?P<note>[^)\n]*)\))?",
    ))
});
static LINE_COMMENT: LazyLock<Regex> = LazyLock::new(|| re(r"(?m)(^|\s)--.*$"));
static BLOCK_COMMENT: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)\[-.*?-\]"));
static WHITESPACE: LazyLock<Regex> = LazyLock::new(|| re(r"\s+"));

/// Replace a comment with spaces (newlines kept) so character offsets stay valid.
fn blank_out(s: &str) -> String {
    s.chars().map(|c| if c == '\n' { '\n' } else { ' ' }).collect()
}

pub fn strip_comments(text: &str) -> String {
    let text = BLOCK_COMMENT.replace_all(text, |c: &regex::Captures| blank_out(&c[0]));
    LINE_COMMENT
        .replace_all(&text, |c: &regex::Captures| {
            let lead = &c[1];
            format!("{lead}{}", blank_out(&c[0][lead.len()..]))
        })
        .into_owned()
}

fn text_item(value: &str) -> Option<Item> {
    let value = WHITESPACE.replace_all(value, " ");
    (!value.is_empty()).then(|| Item::Text { value: value.into_owned() })
}

// Python's `\w` is letters, numbers (including `½`) and `_`, without combining marks.
fn is_word_or_marker(c: char) -> bool {
    matches!(c, '_' | '@' | '#' | '~') || PY_WORD.is_match(c.encode_utf8(&mut [0; 4]))
}

static PY_WORD: LazyLock<Regex> = LazyLock::new(|| re(r"^[\p{L}\p{N}]$"));

/// Parse one step's raw text into text/ingredient/cookware/timer items.
pub fn parse_step(text: &str) -> Vec<Item> {
    let clean = strip_comments(text);
    let chars_before = |byte: usize| clean[..byte].chars().count();
    let mut items = Vec::new();
    let mut pos = 0; // end of the last token (bytes)
    let mut search = 0;
    while let Some(m) = TOKEN.captures_at(&clean, search) {
        let whole = m.get(0).unwrap();
        if clean[..whole.start()].chars().next_back().is_some_and(is_word_or_marker) {
            search = whole.start() + clean[whole.start()..].chars().next().map_or(1, char::len_utf8);
            continue;
        }
        if whole.start() > pos
            && let Some(t) = text_item(&clean[pos..whole.start()])
        {
            items.push(t);
        }
        let note = m.name("note").map_or("", |n| n.as_str()).trim().to_string();
        let (start, end) = (chars_before(whole.start()), chars_before(whole.end()));
        let name = || m.name("mname").or(m.name("sname")).map_or("", |n| n.as_str()).trim().to_string();
        match m.name("kind").map(|k| k.as_str()) {
            Some("@") => {
                let mods = m.name("mods").map_or("", |g| g.as_str());
                let q = parse_quantity(m.name("mq").map_or("", |g| g.as_str()));
                items.push(Item::Ingredient(Ingredient {
                    name: name(),
                    amount: q.amount,
                    amount_max: q.amount_max,
                    amount_text: q.amount_text,
                    unit: q.unit,
                    fixed: q.fixed,
                    note,
                    optional: mods.contains('?'),
                    hidden: mods.contains('-'),
                    reference: mods.contains('&'),
                    start,
                    end,
                    quantity: None,
                }));
            }
            Some(_) => items.push(Item::Cookware { name: name(), note, start, end }),
            None => {
                let q = parse_quantity(m.name("tq").map_or("", |g| g.as_str()));
                items.push(Item::Timer(Timer {
                    name: m.name("tname").map_or("", |g| g.as_str()).trim().to_string(),
                    amount: q.amount,
                    amount_max: q.amount_max,
                    amount_text: q.amount_text,
                    unit: q.unit,
                    start,
                    end,
                    quantity: None,
                }));
            }
        }
        pos = whole.end();
        search = pos;
    }
    if pos < clean.len()
        && let Some(t) = text_item(&clean[pos..])
    {
        items.push(t);
    }
    // trim whitespace at both ends of the step
    if let Some(Item::Text { value }) = items.first_mut() {
        *value = value.trim_start().to_string();
    }
    if let Some(Item::Text { value }) = items.last_mut() {
        *value = value.trim_end().to_string();
    }
    items.retain(|i| !matches!(i, Item::Text { value } if value.is_empty()));
    items
}

// ---------------------------------------------------------------- document level

static FRONT_MATTER: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?s)\A\x{FEFF}?---[ \t]*\r?\n(.*?)\r?\n---[ \t]*(?:\r?\n|\z)"));
static LEGACY_META: LazyLock<Regex> = LazyLock::new(|| re(r"^>>\s*([^:]+?)\s*:\s*(.*?)\s*$"));
static SECTION: LazyLock<Regex> = LazyLock::new(|| re(r"^=+\s*(.*?)\s*=*\s*$"));

pub fn split_front_matter(source: &str) -> Result<(Meta, String), CooklangError> {
    let source = source.replace("\r\n", "\n");
    let Some(m) = FRONT_MATTER.captures(&source) else {
        return Ok((Meta::new(), source.trim_start_matches('\u{feff}').to_string()));
    };
    let meta = load_yaml(&m[1])
        .map_err(|e| CooklangError(format!("Metadaten (Front Matter) sind kein gültiges YAML: {e}")))?;
    let meta = match meta {
        Value::Object(map) => map,
        v if !py::truthy(&v) => Meta::new(),
        _ => {
            return Err(CooklangError("Metadaten (Front Matter) müssen aus 'schlüssel: wert'-Zeilen bestehen.".into()));
        }
    };
    Ok((meta, source[m.get(0).unwrap().end()..].to_string()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockKind {
    Step,
    Section,
    Note,
}

/// A raw block for the structured editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawBlock {
    #[serde(rename = "type")]
    pub kind: BlockKind,
    pub text: String,
}

/// Split a recipe into metadata and raw blocks for the structured editor.
///
/// Legacy `>>` metadata lines are merged into the metadata and removed.
pub fn split_blocks(source: &str) -> Result<(Meta, Vec<RawBlock>), CooklangError> {
    let (mut meta, body) = split_front_matter(source)?;
    let mut blocks: Vec<RawBlock> = Vec::new();
    let mut para: Vec<&str> = Vec::new();
    let mut note_open = false; // the last block is a note that the next "> " line continues
    let flush = |para: &mut Vec<&str>, blocks: &mut Vec<RawBlock>| {
        if !para.is_empty() {
            blocks.push(RawBlock { kind: BlockKind::Step, text: para.join("\n") });
            para.clear();
        }
    };

    let mut in_block_comment = false;
    for line in body.split('\n') {
        let stripped = line.trim();
        if in_block_comment {
            para.push(line);
            if line.contains("-]") {
                in_block_comment = false;
            }
            continue;
        }
        if stripped.is_empty() {
            flush(&mut para, &mut blocks);
            continue;
        }
        if para.is_empty()
            && let Some(lm) = LEGACY_META.captures(stripped)
        {
            meta.entry(lm[1].to_string()).or_insert_with(|| coerce(&lm[2]));
            continue;
        }
        if stripped.starts_with('=')
            && let Some(sm) = SECTION.captures(stripped)
        {
            flush(&mut para, &mut blocks);
            blocks.push(RawBlock { kind: BlockKind::Section, text: sm[1].to_string() });
            note_open = false;
            continue;
        }
        if let Some(rest) = stripped.strip_prefix('>')
            && !rest.starts_with('>')
        {
            flush(&mut para, &mut blocks);
            let text = rest.trim();
            match blocks.last_mut() {
                Some(last) if note_open && last.kind == BlockKind::Note => {
                    last.text.push('\n');
                    last.text.push_str(text);
                }
                _ => {
                    blocks.push(RawBlock { kind: BlockKind::Note, text: text.to_string() });
                    note_open = true;
                }
            }
            continue;
        }
        note_open = false;
        if let Some((_, after)) = line.split_once("[-")
            && !after.contains("-]")
        {
            in_block_comment = true;
        }
        para.push(line);
    }
    flush(&mut para, &mut blocks);
    Ok((meta, blocks))
}

fn coerce(value: &str) -> Value {
    if value.is_empty() {
        return Value::String(String::new());
    }
    load_yaml(value).unwrap_or_else(|_| Value::String(value.to_string()))
}

pub const META_ORDER: [&str; 12] = [
    "title",
    "status",
    "tags",
    "servings",
    "form",
    "prep time",
    "cook time",
    "time required",
    "source",
    "author",
    "variant of",
    "variant base",
];

fn is_empty_value(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        _ => false,
    }
}

/// Write metadata and blocks back to Cooklang source.
pub fn compose(meta: &Meta, blocks: &[RawBlock]) -> String {
    let mut ordered = Meta::new();
    for k in META_ORDER {
        if let Some(v) = meta.get(k).filter(|v| !is_empty_value(v)) {
            ordered.insert(k.to_string(), v.clone());
        }
    }
    for (k, v) in meta {
        if !ordered.contains_key(k) && !is_empty_value(v) {
            ordered.insert(k.clone(), v.clone());
        }
    }
    let mut parts = Vec::new();
    if !ordered.is_empty() {
        parts.push(format!("---\n{}\n---", crate::yaml::dump(&ordered, 1000)));
    }
    for b in blocks {
        let text = b.text.trim();
        if text.is_empty() {
            continue;
        }
        parts.push(match b.kind {
            BlockKind::Section => format!("= {text}"),
            BlockKind::Note => {
                text.split('\n').map(|line| format!("> {line}").trim_end().to_string()).collect::<Vec<_>>().join("\n")
            }
            BlockKind::Step => text.to_string(),
        });
    }
    parts.join("\n\n") + "\n"
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Block {
    Section { name: String },
    Note { text: String },
    Step { number: usize, section: String, items: Vec<Item> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub metadata: Meta,
    pub blocks: Vec<Block>,
}

/// Parse a full recipe into metadata and blocks with items.
pub fn parse(source: &str) -> Result<Parsed, CooklangError> {
    let (metadata, raw_blocks) = split_blocks(source)?;
    let mut blocks = Vec::new();
    let mut number = 0;
    let mut section = String::new();
    for raw in raw_blocks {
        match raw.kind {
            BlockKind::Section => {
                section = raw.text;
                blocks.push(Block::Section { name: section.clone() });
            }
            BlockKind::Note => blocks.push(Block::Note { text: raw.text }),
            BlockKind::Step => {
                let items = parse_step(&raw.text);
                if items.is_empty() {
                    continue;
                }
                number += 1;
                blocks.push(Block::Step { number, section: section.clone(), items });
            }
        }
    }
    Ok(Parsed { metadata, blocks })
}

/// All items of all steps, in recipe order.
pub fn step_items(blocks: &[Block]) -> impl Iterator<Item = &Item> {
    blocks.iter().flat_map(|b| match b {
        Block::Step { items, .. } => items.as_slice(),
        _ => &[],
    })
}

/// All non-hidden ingredient items in recipe order.
pub fn ingredients_of(blocks: &[Block]) -> impl Iterator<Item = &Ingredient> {
    step_items(blocks).filter_map(|i| match i {
        Item::Ingredient(ing) if !ing.hidden => Some(ing),
        _ => None,
    })
}

pub fn cookware_of(blocks: &[Block]) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for item in step_items(blocks) {
        if let Item::Cookware { name, .. } = item
            && !seen.contains(name)
        {
            seen.push(name.clone());
        }
    }
    seen
}

static TOKEN_UNSAFE: LazyLock<Regex> = LazyLock::new(|| re(r"[@#~{}\n]"));

/// Build an ingredient token, always with braces so multi-word names work.
pub fn make_ingredient_token(name: &str, amount: &str, unit: &str, note: &str, fixed: bool, optional: bool) -> String {
    let name = TOKEN_UNSAFE.replace_all(name, "");
    let mut qty = amount.trim().to_string();
    if !unit.trim().is_empty() {
        qty = format!("{qty}%{}", unit.trim());
    }
    if fixed && !qty.is_empty() {
        qty = format!("={qty}");
    }
    let mut token = format!("@{}{}{{{qty}}}", if optional { "?" } else { "" }, name.trim());
    if !note.trim().is_empty() {
        token += &format!("({})", note.trim());
    }
    token
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ing(items: &[Item]) -> Vec<&Ingredient> {
        items
            .iter()
            .filter_map(|i| match i {
                Item::Ingredient(x) => Some(x),
                _ => None,
            })
            .collect()
    }

    fn text(v: &str) -> Item {
        Item::Text { value: v.into() }
    }

    #[test]
    fn parse_amount_variants() {
        type Case<'a> = (&'a str, (Option<f64>, Option<f64>));
        let cases: [Case; 12] = [
            ("2", (Some(2.0), None)),
            ("1,5", (Some(1.5), None)),
            ("1.5", (Some(1.5), None)),
            ("1/2", (Some(0.5), None)),
            ("1 1/2", (Some(1.5), None)),
            ("½", (Some(0.5), None)),
            ("1½", (Some(1.5), None)),
            ("2-3", (Some(2.0), Some(3.0))),
            ("2 – 3", (Some(2.0), Some(3.0))),
            ("etwas", (None, None)),
            ("", (None, None)),
            ("1/0", (None, None)),
        ];
        for (input, expected) in cases {
            assert_eq!(parse_amount(input), expected, "{input}");
        }
    }

    #[test]
    fn parse_quantity_variants() {
        assert_eq!(
            parse_quantity("200%g"),
            Quantity {
                amount: Some(200.0),
                amount_max: None,
                amount_text: "200".into(),
                unit: "g".into(),
                fixed: false
            }
        );
        assert!(parse_quantity("=1%Prise").fixed);
        assert_eq!(parse_quantity("200 g").unit, "g");
        assert_eq!(parse_quantity("1 1/2 cups").amount, Some(1.5));
        assert_eq!(parse_quantity("1 1/2 cups").unit, "cups");
        assert_eq!(parse_quantity("eine Handvoll").amount, None);
        assert_eq!(parse_quantity("eine Handvoll").amount_text, "eine Handvoll");
    }

    #[test]
    fn single_and_multi_word_ingredients() {
        let items = parse_step("Mix @flour and stir in @brown sugar{100%g} with @salt.");
        let names: Vec<_> = ing(&items).iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["flour", "brown sugar", "salt"]);
        assert_eq!(ing(&items)[1].amount, Some(100.0));
        // punctuation after a single-word ingredient stays text
        assert_eq!(items.last().unwrap(), &text("."));
    }

    #[test]
    fn umlauts_note_and_modifiers() {
        let items = parse_step("@Zwiebel{1}(gewürfelt) und @?Muskatnuss{1%Prise} und @-Wasser{}");
        let i = ing(&items);
        assert_eq!((i[0].name.as_str(), i[0].note.as_str()), ("Zwiebel", "gewürfelt"));
        assert!(i[1].optional);
        assert!(i[2].hidden);
    }

    #[test]
    fn cookware_and_timers() {
        let items = parse_step("In der #Pfanne ~{5%Minuten} braten, dann im #großen Topf{} ~ruhen{1%h} lassen.");
        let kinds: Vec<_> = items
            .iter()
            .filter_map(|i| match i {
                Item::Cookware { name, .. } => Some(("cookware", name.as_str())),
                Item::Timer(t) => Some(("timer", t.name.as_str())),
                _ => None,
            })
            .collect();
        assert_eq!(kinds, [("cookware", "Pfanne"), ("timer", ""), ("cookware", "großen Topf"), ("timer", "ruhen")]);
        let timers: Vec<_> = items.iter().filter_map(|i| if let Item::Timer(t) = i { Some(t) } else { None }).collect();
        assert_eq!((timers[1].amount, timers[1].unit.as_str()), (Some(1.0), "h"));
    }

    #[test]
    fn email_and_tilde_text_are_not_tokens() {
        let items = parse_step("Frag info@example.com, ca. ~5 Minuten");
        assert!(items.iter().all(|i| matches!(i, Item::Text { .. })));
    }

    #[test]
    fn offsets_point_into_raw_text_in_characters() {
        let text = "Erst @Mehl{200%g} -- Kommentar @Zucker{1}\nund dann @Eier{2} dazu.";
        let items = parse_step(text);
        let chars: Vec<char> = text.chars().collect();
        for i in ing(&items) {
            let token: String = chars[i.start..i.end].iter().collect();
            assert!(token.starts_with(&format!("@{}", i.name)), "{token}");
        }
        let names: Vec<_> = ing(&items).iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["Mehl", "Eier"]); // commented token ignored
        // umlauts before a token count as one character each (as in JavaScript)
        let items = parse_step("Füge @Salz{} hinzu");
        assert_eq!((ing(&items)[0].start, ing(&items)[0].end), (5, 12));
    }

    #[test]
    fn block_comment_removed() {
        let items = parse_step("A [- @geheim{1} -] B");
        assert!(ing(&items).is_empty());
        assert_eq!(items, [text("A B")]);
    }

    #[test]
    fn newlines_in_step_become_spaces() {
        assert_eq!(parse_step("Zeile eins\nZeile zwei"), [text("Zeile eins Zeile zwei")]);
    }

    const SAMPLE: &str = "---\ntitle: Test\ntags: [a, b]\nservings: 4\n---\n\n= Teig\n\nMische @Mehl{200%g} und @Milch{250%ml}.\nGut rühren.\n\n> Ein Tipp\n> über zwei Zeilen\n\nBacke ~{20%min}.\n";

    #[test]
    fn parse_document() {
        let doc = parse(SAMPLE).unwrap();
        assert_eq!(doc.metadata["title"], "Test");
        let types: Vec<_> = doc
            .blocks
            .iter()
            .map(|b| match b {
                Block::Section { .. } => "section",
                Block::Note { .. } => "note",
                Block::Step { .. } => "step",
            })
            .collect();
        assert_eq!(types, ["section", "step", "note", "step"]);
        let Block::Step { number, section, .. } = &doc.blocks[1] else { panic!() };
        assert_eq!((*number, section.as_str()), (1, "Teig"));
        assert!(matches!(doc.blocks[3], Block::Step { number: 2, .. }));
        assert_eq!(doc.blocks[2], Block::Note { text: "Ein Tipp\nüber zwei Zeilen".into() });
    }

    #[test]
    fn section_directly_followed_by_step_and_legacy_metadata() {
        let (meta, blocks) = split_blocks(">> servings: 2\n>> title: Alt\n== Soße ==\nRühren.\n").unwrap();
        assert_eq!(Value::Object(meta), json!({"servings": 2, "title": "Alt"}));
        assert_eq!(
            blocks,
            [
                RawBlock { kind: BlockKind::Section, text: "Soße".into() },
                RawBlock { kind: BlockKind::Step, text: "Rühren.".into() },
            ]
        );
    }

    #[test]
    fn invalid_front_matter_raises_german_error() {
        let err = parse("---\ntitle: [kaputt\n---\nText").unwrap_err();
        assert!(err.0.contains("YAML"), "{err}");
    }

    #[test]
    fn compose_roundtrip() {
        let (meta, blocks) = split_blocks(SAMPLE).unwrap();
        let again = compose(&meta, &blocks);
        assert_eq!(split_blocks(&again).unwrap(), (meta, blocks));
        assert!(again.starts_with("---\ntitle: Test\ntags:\n- a\n- b\nservings: 4\n---\n"), "{again}");
    }

    #[test]
    fn compose_orders_metadata_and_drops_empty() {
        let meta = json!({"source": "x", "title": "T", "status": "gesammelt", "form": ""});
        let src = compose(meta.as_object().unwrap(), &[RawBlock { kind: BlockKind::Step, text: " A ".into() }]);
        assert_eq!(src, "---\ntitle: T\nstatus: gesammelt\nsource: x\n---\n\nA\n");
    }

    #[test]
    fn crlf_and_bom() {
        let doc = parse("\u{feff}---\r\ntitle: X\r\n---\r\n\r\nSchritt @Salz.\r\n").unwrap();
        assert_eq!(doc.metadata["title"], "X");
        assert_eq!(ingredients_of(&doc.blocks).next().unwrap().name, "Salz");
    }

    #[test]
    fn make_ingredient_tokens() {
        assert_eq!(make_ingredient_token("Mehl", "200", "g", "", false, false), "@Mehl{200%g}");
        assert_eq!(make_ingredient_token("braune Butter", "", "", "kalt", false, false), "@braune Butter{}(kalt)");
        assert_eq!(make_ingredient_token("Salz", "1", "Prise", "", true, true), "@?Salz{=1%Prise}");
        let token = make_ingredient_token("Me{h}l@", "2", "", "", false, false);
        assert!(matches!(&parse_step(&token)[0], Item::Ingredient(i) if i.name == "Mehl"));
    }

    #[test]
    fn notes_continue_across_blank_lines_until_other_text() {
        let (_, blocks) = split_blocks("> a\n\n> b\n\nSchritt\n\n> c").unwrap();
        let texts: Vec<_> = blocks.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(texts, ["a\nb", "Schritt", "c"]);
    }
}
