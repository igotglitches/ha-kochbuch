//! YAML as PyYAML's `safe_load` / `safe_dump` read and write it (YAML 1.1 rules), so recipe
//! files keep the meaning and the exact text they had with the Python backend:
//! `1:30` is 90, `yes` is true, a repeated key keeps its last value, and strings that would
//! read back as something else get quoted.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Number, Value};
use yaml_rust2::parser::{Event, Parser, Tag};
use yaml_rust2::scanner::TScalarStyle;

use crate::py;

// ---------------------------------------------------------------- resolver (PyYAML's implicit types)

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid regex")
}

static BOOL: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(?:yes|Yes|YES|no|No|NO|true|True|TRUE|false|False|FALSE|on|On|ON|off|Off|OFF)$"));
static FLOAT: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:[-+]?(?:[0-9][0-9_]*)\.[0-9_]*(?:[eE][-+][0-9]+)?|\.[0-9][0-9_]*(?:[eE][-+][0-9]+)?",
        r"|[-+]?[0-9][0-9_]*(?::[0-5]?[0-9])+\.[0-9_]*|[-+]?\.(?:inf|Inf|INF)|\.(?:nan|NaN|NAN))$"
    ))
});
static INT: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:[-+]?0b[0-1_]+|[-+]?0[0-7_]+|[-+]?(?:0|[1-9][0-9_]*)|[-+]?0x[0-9a-fA-F_]+",
        r"|[-+]?[1-9][0-9_]*(?::[0-5]?[0-9])+)$"
    ))
});
static NULL: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:~|null|Null|NULL|)$"));
static TIMESTAMP: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]|[0-9][0-9][0-9][0-9]-[0-9][0-9]?-[0-9][0-9]?",
        r"(?:[Tt]|[ \t]+)[0-9][0-9]?:[0-9][0-9]:[0-9][0-9](?:\.[0-9]*)?(?:[ \t]*(?:Z|[-+][0-9][0-9]?(?::[0-9][0-9])?))?)$"
    ))
});

#[derive(PartialEq, Clone, Copy)]
enum Kind {
    Bool,
    Float,
    Int,
    Null,
    Timestamp,
    Value,
    Str,
}

/// The type PyYAML gives a plain (unquoted) scalar.
fn resolve(s: &str) -> Kind {
    let first = s.chars().next();
    let starts = |set: &str| first.is_some_and(|c| set.contains(c));
    if starts("yYnNtTfFoO") && BOOL.is_match(s) {
        Kind::Bool
    } else if starts("-+0123456789.") && FLOAT.is_match(s) {
        Kind::Float
    } else if starts("-+0123456789") && INT.is_match(s) {
        Kind::Int
    } else if (first.is_none() || starts("~nN")) && NULL.is_match(s) {
        Kind::Null
    } else if starts("0123456789") && TIMESTAMP.is_match(s) {
        Kind::Timestamp
    } else if s == "=" {
        Kind::Value
    } else {
        Kind::Str
    }
}

fn split_sign(s: &str) -> (f64, &str) {
    match s.as_bytes().first() {
        Some(b'-') => (-1.0, &s[1..]),
        Some(b'+') => (1.0, &s[1..]),
        _ => (1.0, s),
    }
}

fn sexagesimal(s: &str) -> f64 {
    s.split(':')
        .rev()
        .zip(std::iter::successors(Some(1.0), |b| Some(b * 60.0)))
        .map(|(d, b)| d.parse::<f64>().unwrap_or(0.0) * b)
        .sum()
}

fn construct_int(s: &str) -> Value {
    let v = s.replace('_', "");
    let (sign, v) = split_sign(&v);
    let parsed = if v == "0" {
        Some(0)
    } else if let Some(b) = v.strip_prefix("0b") {
        i64::from_str_radix(b, 2).ok()
    } else if let Some(h) = v.strip_prefix("0x") {
        i64::from_str_radix(h, 16).ok()
    } else if v.starts_with('0') {
        i64::from_str_radix(v, 8).ok()
    } else if v.contains(':') {
        return Value::from((sign * sexagesimal(v)) as i64);
    } else {
        v.parse::<i64>().ok()
    };
    // shortcut: integers beyond i64 become floats (Python keeps them exact); nobody writes those in a recipe
    parsed.map_or_else(
        || float_value(sign * v.parse::<f64>().unwrap_or(f64::NAN)).unwrap_or(Value::Null),
        |i| Value::from(if sign < 0.0 { -i } else { i }),
    )
}

fn float_value(f: f64) -> Option<Value> {
    Number::from_f64(f).map(Value::Number)
}

fn construct_float(s: &str) -> Value {
    let v = s.replace('_', "").to_lowercase();
    let (sign, v) = split_sign(&v);
    let f = match v {
        ".inf" => f64::INFINITY,
        ".nan" => f64::NAN,
        v if v.contains(':') => sexagesimal(v),
        v => v.parse().unwrap_or(f64::NAN),
    };
    // inf/nan have no JSON form (the Python backend failed on them); they become null
    float_value(sign * f).unwrap_or(Value::Null)
}

fn construct_plain(s: &str) -> Result<Value, String> {
    Ok(match resolve(s) {
        Kind::Bool => Value::Bool(matches!(s.to_lowercase().as_str(), "yes" | "true" | "on")),
        Kind::Float => construct_float(s),
        Kind::Int => construct_int(s),
        Kind::Null => Value::Null,
        // A date reaches the API as its ISO text, which is how the Python backend sent it too.
        // shortcut: date-times keep their written form instead of Python's isoformat(), nobody writes those
        Kind::Timestamp | Kind::Str => Value::String(s.to_string()),
        Kind::Value => return Err("could not determine a constructor for the tag 'tag:yaml.org,2002:value'".into()),
    })
}

// ---------------------------------------------------------------- loading

struct Loader<'a> {
    text: &'a str,
    parser: Parser<std::str::Chars<'a>>,
    anchors: HashMap<usize, Value>,
}

impl Loader<'_> {
    fn next(&mut self) -> Result<Event, String> {
        self.parser.next_token().map(|(ev, _)| ev).map_err(|e| e.to_string())
    }

    fn keep(&mut self, anchor: usize, v: Value) -> Value {
        if anchor > 0 {
            self.anchors.insert(anchor, v.clone());
        }
        v
    }

    fn node(&mut self, ev: Event) -> Result<Value, String> {
        match ev {
            Event::Alias(id) => self.anchors.get(&id).cloned().ok_or_else(|| "found undefined alias".into()),
            Event::Scalar(mut s, style, anchor, tag) => {
                // PyYAML keeps no final line break when a `|`/`>` block ends the text without one
                if matches!(style, TScalarStyle::Literal | TScalarStyle::Folded)
                    && !self.text.ends_with('\n')
                    && s.ends_with('\n')
                    && self.parser.peek().is_ok_and(|(_, m)| m.index() >= self.text.chars().count())
                {
                    s.pop();
                }
                let v = scalar(s, style, tag)?;
                Ok(self.keep(anchor, v))
            }
            Event::SequenceStart(anchor, _) => {
                let mut items = Vec::new();
                loop {
                    match self.next()? {
                        Event::SequenceEnd => break,
                        ev => items.push(self.node(ev)?),
                    }
                }
                Ok(self.keep(anchor, Value::Array(items)))
            }
            Event::MappingStart(anchor, _) => {
                let mut map = Map::new();
                loop {
                    let key = match self.next()? {
                        Event::MappingEnd => break,
                        ev => self.node(ev)?,
                    };
                    let key = match key {
                        Value::String(s) => s,
                        Value::Number(n) => n.as_f64().filter(|_| n.is_f64()).map_or(n.to_string(), py::float_repr),
                        Value::Array(_) | Value::Object(_) => return Err("found unhashable key".into()),
                        other => other.to_string(),
                    };
                    let ev = self.next()?;
                    // shortcut: no `<<` merge keys (PyYAML merges them); recipe front matter never uses them
                    map.insert(key, self.node(ev)?); // a repeated key keeps its first place and its last value, like a dict
                }
                Ok(self.keep(anchor, Value::Object(map)))
            }
            other => Err(format!("unexpected {other:?}")),
        }
    }
}

fn scalar(s: String, style: TScalarStyle, tag: Option<Tag>) -> Result<Value, String> {
    let Some(tag) = tag else {
        return if style == TScalarStyle::Plain { construct_plain(&s) } else { Ok(Value::String(s)) };
    };
    match (tag.handle.as_str(), tag.suffix.as_str()) {
        ("tag:yaml.org,2002:", "str") => Ok(Value::String(s)),
        // shortcut: other core tags read the value by the plain rules instead of forcing the type
        ("tag:yaml.org,2002:", "int" | "float" | "bool" | "null" | "timestamp") => construct_plain(&s),
        (handle, suffix) => Err(format!("could not determine a constructor for the tag '{handle}{suffix}'")),
    }
}

/// `yaml.safe_load`: the single document in `text` as JSON (null when there is none).
pub fn load(text: &str) -> Result<Value, String> {
    let mut l = Loader { text, parser: Parser::new_from_str(text), anchors: HashMap::new() };
    let mut doc = None;
    loop {
        match l.next()? {
            Event::StreamStart | Event::DocumentEnd | Event::Nothing => {}
            Event::StreamEnd => return Ok(doc.unwrap_or(Value::Null)),
            Event::DocumentStart if doc.is_some() => return Err("expected a single document in the stream".into()),
            Event::DocumentStart => {
                let ev = l.next()?;
                doc = Some(l.node(ev)?);
            }
            ev => doc = Some(l.node(ev)?),
        }
    }
}

// ---------------------------------------------------------------- dumping (PyYAML's emitter, block style)

#[derive(Default)]
struct Analysis {
    empty: bool,
    multiline: bool,
    allow_block_plain: bool,
    allow_single_quoted: bool,
}

fn is_break(c: char) -> bool {
    matches!(c, '\n' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

fn is_blank(c: char) -> bool {
    matches!(c, '\0' | ' ' | '\t' | '\r') || is_break(c)
}

fn is_printable_unicode(c: char) -> bool {
    matches!(c, '\u{A0}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}')
}

/// Port of PyYAML's `Emitter.analyze_scalar` (with `allow_unicode=True`), reduced to what block style needs.
fn analyze(text: &str) -> Analysis {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return Analysis { empty: true, multiline: false, allow_block_plain: true, allow_single_quoted: true };
    }
    let mut block_indicators = text.starts_with("---") || text.starts_with("...");
    let (mut line_breaks, mut special) = (false, false);
    let (mut leading_space, mut leading_break, mut trailing_space, mut trailing_break) = (false, false, false, false);
    let (mut break_space, mut space_break) = (false, false);
    let (mut previous_space, mut previous_break) = (false, false);
    let mut preceded_by_whitespace = true;
    let mut followed_by_whitespace = chars.len() == 1 || is_blank(chars[1]);
    let last = chars.len() - 1;
    for (i, &ch) in chars.iter().enumerate() {
        if i == 0 {
            if "#,[]{}&*!|>'\"%@`".contains(ch) {
                block_indicators = true;
            }
            if matches!(ch, '?' | ':' | '-') && followed_by_whitespace {
                block_indicators = true;
            }
        } else if (ch == ':' && followed_by_whitespace) || (ch == '#' && preceded_by_whitespace) {
            block_indicators = true;
        }
        if is_break(ch) {
            line_breaks = true;
        }
        if !(ch == '\n' || (' '..='~').contains(&ch))
            && !((ch == '\u{85}' || is_printable_unicode(ch) || ch >= '\u{10000}') && ch != '\u{FEFF}')
        {
            special = true;
        }
        if ch == ' ' {
            leading_space |= i == 0;
            trailing_space |= i == last;
            break_space |= previous_break;
            (previous_space, previous_break) = (true, false);
        } else if is_break(ch) {
            leading_break |= i == 0;
            trailing_break |= i == last;
            space_break |= previous_space;
            (previous_space, previous_break) = (false, true);
        } else {
            (previous_space, previous_break) = (false, false);
        }
        preceded_by_whitespace = is_blank(ch);
        followed_by_whitespace = i + 2 > last || is_blank(chars[i + 2]);
    }
    let mut a = Analysis { empty: false, multiline: line_breaks, allow_block_plain: true, allow_single_quoted: true };
    if leading_space || leading_break || trailing_space || trailing_break || line_breaks || block_indicators {
        a.allow_block_plain = false;
    }
    if break_space || space_break || special {
        a.allow_block_plain = false;
        a.allow_single_quoted = false;
    }
    a
}

struct Emitter {
    out: String,
    column: usize,
    whitespace: bool,
    width: usize,
}

impl Emitter {
    fn write(&mut self, s: &str) {
        self.out.push_str(s);
        self.column += s.chars().count();
    }

    fn line_break(&mut self, br: char) {
        self.out.push(br);
        self.column = 0;
        self.whitespace = true;
    }

    fn indent(&mut self, indent: usize) {
        if self.column > indent || (self.column == indent && !self.whitespace) {
            self.line_break('\n');
        }
        if self.column < indent {
            self.whitespace = true;
            self.write(&" ".repeat(indent - self.column));
        }
    }

    /// A new block line (key or `- `) at `indent`; the first line of the document needs no break.
    fn block_line(&mut self, indent: usize) {
        if !self.out.is_empty() {
            self.line_break('\n');
        }
        self.write(&" ".repeat(indent));
        self.whitespace = true;
    }

    fn indicator(&mut self, s: &str, need_whitespace: bool) {
        let data = if self.whitespace || !need_whitespace { s.to_string() } else { format!(" {s}") };
        self.write(&data);
        self.whitespace = false;
    }

    fn mapping(&mut self, map: &Map<String, Value>, indent: usize, inline_first: bool) {
        for (i, (k, v)) in map.iter().enumerate() {
            if i == 0 && inline_first {
                self.indent(indent);
            } else {
                self.block_line(indent);
            }
            self.string(k, indent, true); // shortcut: no `? ` form for keys over 128 characters
            self.indicator(":", false);
            self.value(v, indent, true);
        }
    }

    fn sequence(&mut self, items: &[Value], indent: usize, inline_first: bool) {
        for (i, v) in items.iter().enumerate() {
            if i == 0 && inline_first {
                self.indent(indent);
            } else {
                self.block_line(indent);
            }
            self.indicator("-", true);
            self.value(v, indent, false);
        }
    }

    /// The value after `key:` (`under_key`) or after `-`, where `at` is that key's or dash's column.
    fn value(&mut self, v: &Value, at: usize, under_key: bool) {
        match v {
            Value::Object(m) if m.is_empty() => self.indicator("{}", true),
            Value::Array(a) if a.is_empty() => self.indicator("[]", true),
            Value::Object(m) => self.mapping(m, at + 2, !under_key),
            Value::Array(a) if under_key => self.sequence(a, at, false), // indentless, like PyYAML
            Value::Array(a) => self.sequence(a, at + 2, true),
            Value::String(s) => self.string(s, at + 2, false),
            Value::Null => self.plain("null", at + 2, true),
            Value::Bool(b) => self.plain(if *b { "true" } else { "false" }, at + 2, true),
            Value::Number(n) => {
                let text = match n.as_f64().filter(|_| n.is_f64()) {
                    Some(f) => float_text(f),
                    None => n.to_string(),
                };
                self.plain(&text, at + 2, true)
            }
        }
    }

    fn string(&mut self, s: &str, indent: usize, simple_key: bool) {
        let a = analyze(s);
        let implicit = resolve(s) == Kind::Str;
        if implicit && !(simple_key && (a.empty || a.multiline)) && a.allow_block_plain {
            self.plain(s, indent, !simple_key)
        } else if a.allow_single_quoted && !(simple_key && a.multiline) {
            self.single_quoted(s, indent, !simple_key)
        } else {
            self.double_quoted(s, indent, !simple_key)
        }
    }

    fn plain(&mut self, text: &str, indent: usize, split: bool) {
        if text.is_empty() {
            return;
        }
        if !self.whitespace {
            self.write(" ");
        }
        self.whitespace = false;
        let chars: Vec<char> = text.chars().collect();
        let (mut start, mut spaces) = (0, false);
        for end in 0..=chars.len() {
            let ch = chars.get(end).copied();
            if spaces {
                if ch != Some(' ') {
                    if start + 1 == end && self.column > self.width && split {
                        self.indent(indent);
                        self.whitespace = false;
                    } else {
                        self.write(&chars[start..end].iter().collect::<String>());
                    }
                    start = end;
                }
            } else if ch.is_none_or(|c| c == ' ' || is_break(c)) {
                self.write(&chars[start..end].iter().collect::<String>());
                start = end;
            }
            spaces = ch == Some(' ');
        }
    }

    fn single_quoted(&mut self, text: &str, indent: usize, split: bool) {
        self.indicator("'", true);
        let chars: Vec<char> = text.chars().collect();
        let n = chars.len();
        let (mut start, mut spaces, mut breaks) = (0, false, false);
        for end in 0..=n {
            let ch = chars.get(end).copied();
            if spaces {
                if ch != Some(' ') {
                    if start + 1 == end && self.column > self.width && split && start != 0 && end != n {
                        self.indent(indent);
                    } else {
                        self.write(&chars[start..end].iter().collect::<String>());
                    }
                    start = end;
                }
            } else if breaks {
                if ch.is_none_or(|c| !is_break(c)) {
                    if chars[start] == '\n' {
                        self.line_break('\n');
                    }
                    for &br in &chars[start..end] {
                        self.line_break(br);
                    }
                    self.indent(indent);
                    start = end;
                }
            } else if ch.is_none_or(|c| c == ' ' || c == '\'' || is_break(c)) && start < end {
                self.write(&chars[start..end].iter().collect::<String>());
                start = end;
            }
            if ch == Some('\'') {
                self.write("''");
                start = end + 1;
            }
            if let Some(c) = ch {
                spaces = c == ' ';
                breaks = is_break(c);
            }
        }
        self.indicator("'", false);
    }

    fn double_quoted(&mut self, text: &str, indent: usize, split: bool) {
        self.indicator("\"", true);
        let chars: Vec<char> = text.chars().collect();
        let n = chars.len();
        let mut start = 0;
        for end in 0..=n {
            let ch = chars.get(end).copied();
            if ch.is_none_or(|c| {
                "\"\\\u{85}\u{2028}\u{2029}\u{FEFF}".contains(c)
                    || !((' '..='~').contains(&c) || is_printable_unicode(c))
            }) {
                if start < end {
                    self.write(&chars[start..end].iter().collect::<String>());
                    start = end;
                }
                if let Some(c) = ch {
                    let esc = match c {
                        '\0' => "0".into(),
                        '\x07' => "a".into(),
                        '\x08' => "b".into(),
                        '\t' => "t".into(),
                        '\n' => "n".into(),
                        '\x0B' => "v".into(),
                        '\x0C' => "f".into(),
                        '\r' => "r".into(),
                        '\x1B' => "e".into(),
                        '"' => "\"".into(),
                        '\\' => "\\".into(),
                        '\u{85}' => "N".into(),
                        '\u{A0}' => "_".into(),
                        '\u{2028}' => "L".into(),
                        '\u{2029}' => "P".into(),
                        c if c <= '\u{FF}' => format!("x{:02X}", c as u32),
                        c if c <= '\u{FFFF}' => format!("u{:04X}", c as u32),
                        c => format!("U{:08X}", c as u32),
                    };
                    self.write(&format!("\\{esc}"));
                    start = end + 1;
                }
            }
            if 0 < end
                && end + 1 < n
                && (ch == Some(' ') || start >= end)
                && self.column + end.saturating_sub(start) > self.width
                && split
            {
                let data: String = chars[start.min(end)..end].iter().collect();
                start = start.max(end);
                self.write(&format!("{data}\\"));
                self.indent(indent);
                self.whitespace = false;
                if chars[start] == ' ' {
                    self.write("\\");
                }
            }
        }
        self.indicator("\"", false);
    }
}

/// PyYAML's float text: Python's `repr`, lower case, `.0` before a bare exponent.
fn float_text(f: f64) -> String {
    if f.is_nan() {
        return ".nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { ".inf" } else { "-.inf" }.into();
    }
    let r = py::float_repr(f);
    if !r.contains('.') && r.contains('e') { r.replacen('e', ".0e", 1) } else { r }
}

/// `yaml.safe_dump(meta, allow_unicode=True, sort_keys=False, width=width).strip()`.
pub fn dump(meta: &Map<String, Value>, width: usize) -> String {
    if meta.is_empty() {
        return "{}".into();
    }
    let mut e = Emitter { out: String::new(), column: 0, whitespace: true, width };
    e.mapping(meta, 0, false);
    e.out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn loads_like_pyyaml() {
        let v = load("prep time: 1:30\nstatus: yes\ndate: 2024-01-01\nx: 1_000\no: 017\nf: 1e5\ng: 1.5e+3\nn: ~\nservings: 2\nservings: 3\ne:\n").unwrap();
        assert_eq!(
            v,
            json!({"prep time": 90, "status": true, "date": "2024-01-01", "x": 1000, "o": 15, "f": "1e5", "g": 1500.0, "n": null, "servings": 3, "e": null})
        );
        assert_eq!(load("a: '1:30'\nb: \"yes\"\nc: !!str 12").unwrap(), json!({"a": "1:30", "b": "yes", "c": "12"}));
        assert_eq!(load("").unwrap(), Value::Null);
        assert_eq!(load("a: |\n  x\n  y\nb: |\n  ä\n  z").unwrap(), json!({"a": "x\ny\n", "b": "ä\nz"}));
        assert_eq!(load("b: >\n  ä\n  z\n").unwrap(), json!({"b": "ä z\n"}));
        assert!(load("a: =").is_err());
        assert!(load("a: 1\n---\nb: 2").is_err());
    }

    #[test]
    fn dumps_like_pyyaml() {
        // expected texts come from PyYAML 6 `safe_dump(..., allow_unicode=True, sort_keys=False)`
        let meta = json!({
            "title": "2024-01-01", "prep time": "1:30", "status": "yes", "empty": "", "n": null,
            "servings": 4.0, "big": 1e16, "tags": ["Suppe", "#x", "a: b"], "nested": {"a": [1, {"b": 2, "c": []}], "d": {}},
            "multi": "zeile1\nzeile2", "quote": "x'y", "tab": "a\tb", "ä": "Größe ½", "lead": " x", "list": [[1, 2]]
        });
        let expected = "title: '2024-01-01'\nprep time: '1:30'\nstatus: 'yes'\nempty: ''\nn: null\nservings: 4.0\nbig: 1.0e+16\ntags:\n- Suppe\n- '#x'\n- 'a: b'\nnested:\n  a:\n  - 1\n  - b: 2\n    c: []\n  d: {}\nmulti: 'zeile1\n\n  zeile2'\nquote: x'y\ntab: \"a\\tb\"\nä: Größe ½\nlead: ' x'\nlist:\n- - 1\n  - 2";
        assert_eq!(dump(meta.as_object().unwrap(), 1000), expected);
        let long = json!({"title": "wort ".repeat(20).trim()});
        assert_eq!(
            dump(long.as_object().unwrap(), 80),
            "title: wort wort wort wort wort wort wort wort wort wort wort wort wort wort wort\n  wort wort wort wort wort"
        );
    }
}
