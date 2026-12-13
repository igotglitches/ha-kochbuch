//! Capture recipes from a link, free text or photos into a draft.
//!
//! Flow: source -> (schema.org data | page text | free text | photos) -> AI task in Home Assistant
//! -> Cooklang draft -> user reviews it in the editor -> saved recipe.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::{Map, Value, json};

use crate::cooklang::{self, Meta};
use crate::py;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid regex")
}

// ------------------------------------------------------------------ prompt

const INSTRUCTIONS: &str = r"You convert a recipe into Cooklang for a German personal cookbook. Output German.
Keep the author's wording, only tidy it. Never invent ingredients, amounts or steps.

RULES for 'body':
1. One step per paragraph, separated by one blank line.
2. EVERY ingredient must be marked exactly where it is first used: @Name{amount%unit}. The amount and
   unit go ONLY inside the braces: remove the amount words from the sentence (write '@Öl{2%EL}', not
   'zwei EL @Öl{}' and never '@EL{...}'). Units are never ingredients. Without unit: @Eier{2}.
   Without amount: @Salz{}. Names with spaces: @rote Zwiebeln{2}. Preparation in parentheses directly
   after the braces: @Zwiebel{1}(klein geschnitten). Mark each ingredient only ONCE; later mentions are
   plain words.
   NEVER guess an amount: if the source gives none, the braces stay empty (@Zimt{}, @Beeren{}), even
   for spices or toppings. Alternatives and vague hints go into the parentheses:
   @Mandelmilch{150%ml}(oder Kuhmilch), @Zimt{}(oder andere Gewürze nach Geschmack).
3. Numbers with a dot: 1.5, or fractions 1/2. Never a comma.
4. Cookware with #: #Topf{}, #großer Topf{}.
5. Durations with ~: ~{40%min}, ~{1.5%h}.
6. Section headings alone on a line: == Teig ==
7. Tips from the source as a line starting with '> '.
8. Units: g, kg, ml, l, EL, TL, Prise, Zehe, Becher, Dose, Pck., Bund. Counted pieces have no unit.
   Convert cups/ounces only if the source gives metric values too; otherwise keep them.

EXAMPLE
Source: 'Zwei Eier mit 200 ml Milch und einer Prise Salz verquirlen. Eine Zwiebel fein hacken und in
einem Esslöffel Butter in der Pfanne 3 Minuten dünsten, dann den Teig dazu.'
body:
@Eier{2} mit @Milch{200%ml} und @Salz{1%Prise} verquirlen.

@Zwiebel{1}(fein gehackt) in @Butter{1%EL} in der #Pfanne{} ~{3%min} dünsten, dann den Teig dazugeben.

Before answering, check: every ingredient of the source appears once with @ and its amount; no amount
words remain outside braces; no unit is marked with @.

Other fields: title (as in the source, German), servings (number or empty), prep_time = active work in
minutes, cook_time = cooking/baking time in minutes, total_time = everything from start to serving in
minutes INCLUDING waiting, resting, marinating or 'über Nacht' (overnight = 480); fill total_time only
when it is longer than prep_time + cook_time. Numbers only, empty if unknown.
";

fn kind_hint(kind: &str) -> &'static str {
    match kind {
        "text" => "The recipe was dictated or typed freely; it may be colloquial. Turn it into clear steps.\n",
        "link" => "The recipe comes from a web page. Ignore navigation, ads, comments and other recipes.\n",
        "photo" => {
            "The recipe is on the attached photo(s) (handwritten card or book page, possibly several pages \
             in order). Read it carefully. If a word is illegible, write [?] instead of guessing.\n"
        }
        _ => "",
    }
}

pub fn structure() -> Value {
    let text = json!({"text": {}});
    json!({
        "title": {"description": "Recipe title", "required": true, "selector": text},
        "servings": {"description": "Number of servings", "selector": text},
        "prep_time": {"description": "Active working time in minutes", "selector": text},
        "cook_time": {"description": "Cooking/baking time in minutes", "selector": text},
        "total_time": {"description": "Total minutes incl. resting/overnight, only if longer than prep+cook",
                       "selector": text},
        "tags": {"description": "Comma separated tags from the allowed list", "selector": text},
        "body": {"description": "Recipe steps in Cooklang", "required": true,
                 "selector": {"text": {"multiline": true}}},
    })
}

pub const MAX_TEXT: usize = 15000;

pub fn build_instructions(kind: &str, recipe: &str, allowed_tags: &[String]) -> String {
    let tags_hint = if allowed_tags.is_empty() {
        String::new()
    } else {
        format!("Tags: choose ONLY from this list, comma separated: {}.", allowed_tags.join(", "))
    };
    let recipe = py::truncate_chars(recipe.trim(), MAX_TEXT);
    let recipe = if recipe.is_empty() { "(see attachments)" } else { recipe };
    format!("{INSTRUCTIONS}{tags_hint}\n{}\nRECIPE:\n{recipe}", kind_hint(kind))
}

// ------------------------------------------------------------------ AI answer -> draft

static BRACES: LazyLock<Regex> = LazyLock::new(|| re(r"\{([^{}]*)\}"));
static DECIMAL_COMMA: LazyLock<Regex> = LazyLock::new(|| re(r"([0-9]),([0-9])"));
static INGREDIENT: LazyLock<Regex> = LazyLock::new(|| re(r"@([^@#~{}\n]+?)\{([^{}]*)\}(\([^()\n]*\))?"));
static COOKWARE: LazyLock<Regex> = LazyLock::new(|| re(r"#([^@#~{}\n]+?)\{([^{}]*)\}"));
static MANY_NEWLINES: LazyLock<Regex> = LazyLock::new(|| re(r"\n{3,}"));
static DIGITS: LazyLock<Regex> = LazyLock::new(|| re(r"[0-9]+"));

/// 1,5 -> 1.5 inside Cooklang braces (AI sometimes keeps the German comma).
fn dot_decimals(body: &str) -> String {
    BRACES.replace_all(body, |m: &Captures| format!("{{{}}}", DECIMAL_COMMA.replace_all(&m[1], "$1.$2"))).into_owned()
}

/// An ingredient/cookware marked twice would be listed twice: later mentions become plain words.
fn unmark_repeats(body: &str) -> String {
    let unmark = |pattern: &Regex, text: &str| {
        let mut seen = std::collections::HashSet::new();
        pattern
            .replace_all(text, |m: &Captures| {
                let name = m[1].trim().to_string();
                if seen.insert(py::casefold(&name)) { m[0].to_string() } else { name }
            })
            .into_owned()
    };
    unmark(&COOKWARE, &unmark(&INGREDIENT, body))
}

fn minutes(value: Option<&Value>) -> Option<u64> {
    let s = py::str_or_empty(value);
    DIGITS.find(&s)?.as_str().parse().ok().filter(|n| *n > 0)
}

/// Turn the structured AI answer into a Cooklang file with front matter.
pub fn draft_from_ai(data: &Map<String, Value>, allowed_tags: &[String], extra: &[(&str, String)]) -> String {
    let body = unmark_repeats(&dot_decimals(py::str_or_empty(data.get("body")).trim()));
    let body = body.replace("\r\n", "\n");
    let body = MANY_NEWLINES.replace_all(&body, "\n\n");
    let mut tags: Vec<String> = Vec::new();
    for t in py::str_or_empty(data.get("tags")).split(',') {
        let key = py::casefold(t.trim());
        if let Some(known) = allowed_tags.iter().find(|a| py::casefold(a) == key)
            && !tags.contains(known)
        {
            tags.push(known.clone());
        }
    }
    let title = py::str_or_empty(data.get("title")).trim().to_string();
    let mut meta = Meta::new();
    meta.insert("title".into(), if title.is_empty() { "Neues Rezept".into() } else { title.into() });
    meta.insert("status".into(), "gesammelt".into());
    if !tags.is_empty() {
        meta.insert("tags".into(), tags.into());
    }
    if let Some(servings) = minutes(data.get("servings")) {
        meta.insert("servings".into(), servings.into());
    }
    let (prep, cook) = (minutes(data.get("prep_time")), minutes(data.get("cook_time")));
    if let Some(p) = prep {
        meta.insert("prep time".into(), format!("{p} min").into());
    }
    if let Some(c) = cook {
        meta.insert("cook time".into(), format!("{c} min").into());
    }
    if let Some(total) = minutes(data.get("total_time"))
        && total > prep.unwrap_or(0) + cook.unwrap_or(0)
    {
        meta.insert("time required".into(), format!("{total} min").into());
    }
    for (key, value) in extra {
        if !value.is_empty() {
            meta.insert((*key).into(), value.as_str().into());
        }
    }
    compose_source(&meta, &body)
}

pub fn compose_source(meta: &Meta, body: &str) -> String {
    format!("---\n{}\n---\n\n{}\n", crate::yaml::dump(meta, 80), body.trim())
}

// ------------------------------------------------------------------ web pages

static JSONLD: LazyLock<Regex> = LazyLock::new(|| re(r"(?si)<script[^>]+application/ld\+json[^>]*>(.*?)</script>"));
static TAGS: LazyLock<Regex> = LazyLock::new(|| re(r"<[^>]+>"));

fn walk<'a>(node: &'a Value, out: &mut Vec<&'a Map<String, Value>>) {
    match node {
        Value::Array(items) => items.iter().for_each(|n| walk(n, out)),
        Value::Object(map) => {
            out.push(map);
            for key in ["@graph", "mainEntity", "itemListElement"] {
                if let Some(child) = map.get(key) {
                    walk(child, out);
                }
            }
        }
        _ => {}
    }
}

fn is_recipe(node: &Map<String, Value>) -> bool {
    match node.get("@type") {
        Some(Value::Array(types)) => types.iter().any(|t| t == "Recipe"),
        Some(t) => t == "Recipe",
        None => false,
    }
}

/// Find a schema.org Recipe in the page's JSON-LD blocks.
pub fn extract_jsonld_recipe(page: &str) -> Option<Map<String, Value>> {
    for m in JSONLD.captures_iter(page) {
        let raw = m[1].trim();
        let Some(data) =
            serde_json::from_str::<Value>(raw).ok().or_else(|| serde_json::from_str(&py::unescape(raw)).ok())
        else {
            continue;
        };
        let mut nodes = Vec::new();
        walk(&data, &mut nodes);
        let index: HashMap<&str, &Map<String, Value>> =
            nodes.iter().filter(|n| n.len() > 1).filter_map(|n| Some((n.get("@id")?.as_str()?, *n))).collect();
        if let Some(recipe) = nodes.iter().find(|n| is_recipe(n)) {
            return Some(resolve_refs(recipe, &index));
        }
    }
    None
}

/// Chefkoch & co. point to image/author elsewhere in the @graph: {"@id": "...#primaryimage"}.
fn resolve_refs(recipe: &Map<String, Value>, index: &HashMap<&str, &Map<String, Value>>) -> Map<String, Value> {
    fn resolve(v: &Value, index: &HashMap<&str, &Map<String, Value>>) -> Value {
        match v {
            Value::Object(m) if m.len() == 1 && m.contains_key("@id") => m["@id"]
                .as_str()
                .and_then(|id| index.get(id))
                .map_or_else(|| v.clone(), |found| Value::Object((*found).clone())),
            Value::Array(items) => Value::Array(items.iter().map(|x| resolve(x, index)).collect()),
            other => other.clone(),
        }
    }
    let mut out = recipe.clone();
    for key in ["image", "author"] {
        let resolved = resolve(recipe.get(key).unwrap_or(&Value::Null), index);
        out.insert(key.into(), resolved);
    }
    out
}

/// 'Studenten-Arrabiata von iffy' -> 'Studenten-Arrabiata' when iffy is the author.
pub fn recipe_title(r: &Map<String, Value>) -> String {
    let title = text(r.get("name"));
    let author = jsonld_author(r);
    let suffix = format!(" von {author}");
    match title.strip_suffix(&suffix) {
        Some(t) if !author.is_empty() => t.to_string(),
        _ => title,
    }
}

static ISO_DURATION: LazyLock<Regex> =
    LazyLock::new(|| re(r"^P(?:([0-9]+)D)?T?(?:([0-9]+)H)?(?:([0-9]+)M)?(?:([0-9]+)S)?$"));

/// 'PT1H30M' -> 90.
pub fn iso_minutes(value: Option<&Value>) -> Option<u64> {
    let s = py::str_or_empty(value);
    let m = ISO_DURATION.captures(s.trim())?;
    if (1..=4).all(|i| m.get(i).is_none()) {
        return None;
    }
    let part = |i: usize| m.get(i).map_or(0, |g| g.as_str().parse::<u64>().unwrap_or(0));
    let total = part(1) * 1440 + part(2) * 60 + part(3);
    (total > 0).then_some(total)
}

/// Plain text of a JSON-LD value (strings, {"text"|"name"}, lists).
pub fn text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => py::unescape(&TAGS.replace_all(s, " ")).trim().to_string(),
        Some(Value::Object(m)) => {
            let inner = py::or(m.get("text")).or_else(|| py::or(m.get("name")));
            text(Some(inner.unwrap_or(&Value::String(String::new()))))
        }
        Some(Value::Array(items)) => items.iter().map(|v| text(Some(v))).collect::<Vec<_>>().join(" "),
        _ => String::new(),
    }
}

static PARAGRAPHS: LazyLock<Regex> = LazyLock::new(|| re(r"\n\s*\n|\r?\n"));

pub fn instructions(value: Option<&Value>) -> Vec<String> {
    let mut out = Vec::new();
    match value {
        Some(Value::String(s)) => {
            let plain = py::unescape(&TAGS.replace_all(s, "\n"));
            out.extend(PARAGRAPHS.split(&plain).map(str::trim).filter(|p| !p.is_empty()).map(String::from));
        }
        Some(Value::Array(items)) => items.iter().for_each(|v| out.extend(instructions(Some(v)))),
        Some(Value::Object(m)) => {
            let section = match m.get("@type") {
                Some(Value::String(t)) => t.contains("HowToSection"),
                Some(Value::Array(ts)) => ts.iter().any(|t| t.as_str().is_some_and(|t| t.contains("HowToSection"))),
                _ => false,
            };
            if section {
                let name = text(m.get("name"));
                if !["", "zubereitung", "anleitung", "instructions", "directions"]
                    .contains(&py::casefold(&name).as_str())
                {
                    out.push(format!("== {name} =="));
                }
                out.extend(instructions(Some(py::or(m.get("itemListElement")).unwrap_or(&json!([])))));
            } else {
                let t = text(py::or(m.get("text")).or_else(|| m.get("name")));
                if !t.is_empty() {
                    out.push(t);
                }
            }
        }
        _ => {}
    }
    out
}

/// The `recipeIngredient` (or `ingredients`) entries.
fn ingredient_values(r: &Map<String, Value>) -> Vec<&Value> {
    match py::or(r.get("recipeIngredient")).or_else(|| py::or(r.get("ingredients"))) {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(v) => vec![v],
        None => vec![],
    }
}

/// Readable summary of a schema.org Recipe for the AI.
pub fn jsonld_to_text(r: &Map<String, Value>) -> String {
    let mut lines = vec![format!("Titel: {}", recipe_title(r))];
    if let Some(y) = py::or(r.get("recipeYield")) {
        let y = match y {
            Value::Array(items) => &items[0],
            other => other,
        };
        lines.push(format!("Portionen: {}", text(Some(y))));
    }
    for (key, label) in [("prepTime", "Arbeitszeit"), ("cookTime", "Koch-/Backzeit"), ("totalTime", "Gesamtzeit")] {
        if let Some(m) = iso_minutes(r.get(key)) {
            lines.push(format!("{label}: {m} Minuten"));
        }
    }
    let desc = text(r.get("description"));
    if !desc.is_empty() {
        lines.push(format!("Beschreibung: {desc}"));
    }
    lines.push("Zutaten:".into());
    lines.extend(ingredient_values(r).into_iter().map(|i| format!("- {}", text(Some(i)))));
    lines.push("Zubereitung:".into());
    lines.extend(instructions(r.get("recipeInstructions")));
    lines.join("\n")
}

pub fn jsonld_image(r: &Map<String, Value>, base_url: &str) -> Option<String> {
    let mut img = r.get("image")?;
    if let Value::Array(items) = img {
        img = items.first()?;
    }
    if let Value::Object(m) = img {
        img = py::or(m.get("url")).or_else(|| m.get("contentUrl"))?;
    }
    let img = img.as_str().filter(|s| !s.is_empty())?;
    Some(url::Url::parse(base_url).and_then(|b| b.join(img)).map_or_else(|_| img.to_string(), String::from))
}

pub fn jsonld_author(r: &Map<String, Value>) -> String {
    let mut a = r.get("author");
    if let Some(Value::Array(items)) = a {
        a = items.first();
    }
    if a.is_some_and(py::truthy) { text(a) } else { String::new() }
}

const REMOVED_ELEMENTS: [&str; 7] = ["script", "style", "noscript", "svg", "nav", "footer", "header"];
static REMOVED_OPEN: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)<(script|style|noscript|svg|nav|footer|header)[^>]*>"));
static REMOVED_CLOSE: LazyLock<HashMap<&str, Regex>> =
    LazyLock::new(|| REMOVED_ELEMENTS.iter().map(|t| (*t, re(&format!("(?i)</{t}>")))).collect());
static LINE_BREAKING: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)<(br|p|li|h\d|div|tr)[^>]*>"));
static SPACES: LazyLock<Regex> = LazyLock::new(|| re(r"[ \t\x{a0}]+"));
static BLANK_LINES: LazyLock<Regex> = LazyLock::new(|| re(r"\n\s*\n+"));
static TITLE: LazyLock<Regex> = LazyLock::new(|| re(r"(?si)<title[^>]*>(.*?)</title>"));

/// Remove `<script>…</script>`, `<nav>…</nav>` etc. (like `<(script|…)[^>]*>.*?</\1>`).
fn remove_elements(page: &str) -> String {
    let mut out = String::with_capacity(page.len());
    let (mut copied, mut search) = (0, 0);
    while let Some(open) = REMOVED_OPEN.captures_at(page, search) {
        let whole = open.get(0).unwrap();
        let tag = open[1].to_lowercase();
        match REMOVED_CLOSE[tag.as_str()].find_at(page, whole.end()) {
            Some(close) => {
                out.push_str(&page[copied..whole.start()]);
                out.push(' ');
                copied = close.end();
                search = close.end();
            }
            None => search = whole.start() + 1,
        }
    }
    out.push_str(&page[copied..]);
    out
}

/// Visible text of a page (fallback when there is no structured recipe).
pub fn page_text(page: &str) -> String {
    let page = remove_elements(page);
    let page = LINE_BREAKING.replace_all(&page, "\n");
    let text = py::unescape(&TAGS.replace_all(&page, " "));
    let text = SPACES.replace_all(&text, " ");
    let text = BLANK_LINES.replace_all(&text, "\n");
    py::truncate_chars(text.trim(), MAX_TEXT).to_string()
}

pub fn page_title(page: &str) -> String {
    TITLE.captures(page).map_or(String::new(), |m| py::unescape(&m[1]).trim().to_string())
}

static HTTP_SCHEME: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^https?://"));

pub fn check_url(url: &str) -> Result<String, &'static str> {
    let mut url = url.trim().to_string();
    if !HTTP_SCHEME.is_match(&url) {
        url = format!("https://{url}");
    }
    // like urllib.parse: scheme before "://", host part up to the first / ? or #
    let (scheme, rest) = url.split_once("://").unwrap_or_default();
    let netloc = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let scheme = scheme.to_lowercase();
    if !(scheme == "http" || scheme == "https") || netloc.is_empty() || !netloc.contains('.') {
        return Err("Das sieht nicht nach einem Link aus.");
    }
    Ok(url)
}

/// Hints for the user, e.g. when the AI produced text the parser rejects.
pub fn validate_draft(source: &str) -> Vec<String> {
    let parsed = match cooklang::parse(source) {
        Ok(p) => p,
        Err(e) => return vec![format!("Der Entwurf enthält einen Formatfehler: {e}")],
    };
    let mut hints = Vec::new();
    if cooklang::ingredients_of(&parsed.blocks).next().is_none() {
        hints.push("Die KI hat keine Zutaten erkannt – bitte prüfen.".into());
    }
    if source.contains("[?]") {
        hints.push("Einige Stellen waren unleserlich und sind mit [?] markiert.".into());
    }
    hints
}

// ------------------------------------------------------------------ quality check & repair

const UNIT_WORDS: [&str; 25] = [
    "el",
    "tl",
    "g",
    "gr",
    "gramm",
    "kg",
    "ml",
    "l",
    "liter",
    "prise",
    "prisen",
    "esslöffel",
    "teelöffel",
    "stück",
    "stk",
    "dose",
    "becher",
    "pck",
    "pck.",
    "päckchen",
    "msp",
    "tasse",
    "cup",
    "tbsp",
    "tsp",
];

/// A problem with an AI draft: text for the AI (repair round) and for the user.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub ai: String,
    pub user: String,
}

/// Check an AI draft.
pub fn quality_problems(source: &str, expected_ingredients: &[String]) -> Vec<Problem> {
    let parsed = match cooklang::parse(source) {
        Ok(p) => p,
        Err(e) => {
            return vec![Problem {
                ai: format!("The Cooklang body cannot be parsed: {e}. Fix the syntax."),
                user: format!("Der Entwurf enthält einen Formatfehler: {e}"),
            }];
        }
    };
    let names: Vec<&str> = cooklang::ingredients_of(&parsed.blocks).map(|i| i.name.as_str()).collect();
    let mut problems = Vec::new();
    if names.is_empty() {
        problems.push(Problem {
            ai: "No ingredient is marked with @. Mark every ingredient with its amount.".into(),
            user: "Die KI hat keine Zutaten erkannt – bitte prüfen.".into(),
        });
    }
    let units: Vec<&str> =
        names.iter().copied().filter(|n| UNIT_WORDS.contains(&py::casefold(n.trim()).as_str())).collect();
    if !units.is_empty() {
        problems.push(Problem {
            ai: format!(
                "These are units, not ingredients: {}. Put units inside the braces of the real ingredient, \
                 e.g. @Öl{{2%EL}}.",
                units.join(", ")
            ),
            user: format!("Einheiten wurden als Zutat erkannt: {}.", units.join(", ")),
        });
    }
    if !expected_ingredients.is_empty() {
        let real = names.len() - units.len();
        let expected = expected_ingredients.len();
        let need = ((expected as f64 * 0.7 + 0.999) as usize).max(1);
        if real < need {
            problems.push(Problem {
                ai: format!(
                    "Only {real} ingredients are marked, but the source lists {expected}: {}. Mark every one of \
                     them with @ and its amount.",
                    expected_ingredients.join("; ")
                ),
                user: format!("Nur {real} von {expected} Zutaten erkannt – bitte prüfen."),
            });
        }
    }
    problems
}

pub fn repair_instructions(instructions: &str, body: &str, problems: &[Problem]) -> String {
    let issues: Vec<String> = problems.iter().map(|p| format!("- {}", p.ai)).collect();
    format!(
        "{instructions}\n\nYOUR PREVIOUS ANSWER (body):\n{body}\n\nIt has these problems:\n{}\nReturn the complete \
         corrected answer (all fields).",
        issues.join("\n")
    )
}

pub fn expected_ingredients(r: Option<&Map<String, Value>>) -> Vec<String> {
    let Some(r) = r else { return vec![] };
    let items = match py::or(r.get("recipeIngredient")) {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(v) => vec![v],
        None => vec![],
    };
    items.into_iter().map(|i| text(Some(i))).filter(|t| !t.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const JSONLD_PAGE: &str = r#"<html><head><title>Linsensuppe | Beispiel</title>
<script type="application/ld+json">{"@context":"https://schema.org","@graph":[{"@type":"WebPage"},
{"@type":["Recipe"],"name":"Linsensuppe","recipeYield":["4","4 Portionen"],"prepTime":"PT15M","cookTime":"PT40M",
"author":{"@type":"Person","name":"Erika"},"image":["/bild.jpg"],
"recipeIngredient":["250 g Tellerlinsen","1 Zwiebel","1,5 l Gemüsebrühe","Salz"],
"recipeInstructions":[{"@type":"HowToStep","text":"Zwiebel anschwitzen."},
{"@type":"HowToSection","name":"Kochen","itemListElement":[{"@type":"HowToStep","text":"Linsen &amp; Brühe 40 Min. kochen."}]}]}]}
</script></head><body>Werbung</body></html>"#;

    pub fn ai_answer() -> Map<String, Value> {
        json!({
            "title": "Linsensuppe",
            "servings": "4 Portionen",
            "prep_time": "15",
            "cook_time": "40 Minuten",
            "tags": "Suppe, vegetarisch, Lecker",
            "body": "@Zwiebel{1}(klein geschnitten) in @Öl{2%EL} anschwitzen.\n\n\n@Tellerlinsen{250%g} und @Gemüsebrühe{1,5%l} dazu, ~{40%min} köcheln.\n\nMit @Salz{} abschmecken, @Tellerlinsen{250%g} sollen weich sein.\n\n> Schmeckt aufgewärmt besser.",
        })
        .as_object()
        .unwrap()
        .clone()
    }

    fn with(mut base: Map<String, Value>, changes: Value) -> Map<String, Value> {
        base.extend(changes.as_object().unwrap().clone());
        base
    }

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn jsonld_is_found_in_graph_and_summarised() {
        let r = extract_jsonld_recipe(JSONLD_PAGE).unwrap();
        assert_eq!(r["name"], "Linsensuppe");
        let t = jsonld_to_text(&r);
        assert!(t.contains("Portionen: 4") && t.contains("Arbeitszeit: 15 Minuten"), "{t}");
        assert!(t.contains("- 1,5 l Gemüsebrühe"));
        assert!(t.contains("== Kochen ==") && t.contains("Linsen & Brühe 40 Min. kochen."));
        assert_eq!(jsonld_author(&r), "Erika");
        assert_eq!(jsonld_image(&r, "https://x.de/rezept").as_deref(), Some("https://x.de/bild.jpg"));
    }

    #[test]
    fn jsonld_references_are_resolved() {
        let page = r##"<script type="application/ld+json">{"@graph":[
    {"@type":"Recipe","name":"Arrabiata von iffy","author":{"@id":"#a"},"image":{"@id":"#img"}},
    {"@type":"Person","@id":"#a","name":"iffy"},{"@type":"ImageObject","@id":"#img","url":"https://x.de/p.jpg"}]}</script>"##;
        let r = extract_jsonld_recipe(page).unwrap();
        assert_eq!(jsonld_author(&r), "iffy");
        assert_eq!(jsonld_image(&r, "https://x.de/").as_deref(), Some("https://x.de/p.jpg"));
        assert_eq!(recipe_title(&r), "Arrabiata");
        assert_eq!(jsonld_to_text(&r).lines().next(), Some("Titel: Arrabiata"));
    }

    #[test]
    fn iso_durations() {
        assert_eq!(iso_minutes(Some(&json!("PT1H30M"))), Some(90));
        assert_eq!(iso_minutes(Some(&json!("P0DT0H20M"))), Some(20));
        assert_eq!(iso_minutes(Some(&json!("PT0S"))), None);
        assert_eq!(iso_minutes(Some(&json!("bald"))), None);
    }

    #[test]
    fn ai_answer_becomes_clean_cooklang() {
        let extra = [("source", "https://x.de".to_string()), ("author", String::new())];
        let src = draft_from_ai(&ai_answer(), &strings(&["Suppe", "vegetarisch"]), &extra);
        assert!(src.contains("@Gemüsebrühe{1.5%l}"), "{src}"); // decimal comma fixed
        assert_eq!(src.matches("@Tellerlinsen").count(), 1); // second mark removed -> counted once
        assert!(src.contains("Tellerlinsen sollen weich sein"));
        assert!(!src.contains("\n\n\n"));
        assert!(src.contains("tags:\n- Suppe\n- vegetarisch\n")); // unknown tag "Lecker" dropped
        assert!(
            src.contains("servings: 4\n") && src.contains("prep time: 15 min") && src.contains("cook time: 40 min")
        );
        assert!(src.contains("source: https://x.de") && !src.contains("author"));
        assert!(validate_draft(&src).is_empty());
        assert!(quality_problems(&src, &strings(&["a", "b", "c", "d"])).is_empty());
    }

    #[test]
    fn repeated_cookware_marked_once() {
        let data = with(ai_answer(), json!({"body": "@Hafer{50%g} ins #Glas{} geben. Das #Glas{} kühlen."}));
        assert!(draft_from_ai(&data, &[], &[]).contains("ins #Glas{} geben. Das Glas kühlen."));
    }

    #[test]
    fn overnight_total_time() {
        let src = draft_from_ai(
            &with(ai_answer(), json!({"prep_time": "10", "cook_time": "", "total_time": "490"})),
            &[],
            &[],
        );
        assert!(
            src.contains("prep time: 10 min") && src.contains("time required: 490 min") && !src.contains("cook time")
        );
        let src = draft_from_ai(&with(ai_answer(), json!({"total_time": "30"})), &[], &[]); // not longer than prep + cook
        assert!(!src.contains("time required"));
    }

    #[test]
    fn instructions_name_kind_and_tags() {
        let text = build_instructions("photo", "", &strings(&["Suppe", "Fisch"]));
        assert!(text.contains("Suppe, Fisch") && text.contains("attached photo") && text.contains("(see attachments)"));
        assert!(text.contains("@Öl{2%EL}"));
        assert!(text.contains("empty if unknown.\nTags: choose ONLY"));
    }

    #[test]
    fn urls() {
        assert_eq!(check_url("chefkoch.de/rezepte/1").unwrap(), "https://chefkoch.de/rezepte/1");
        assert!(check_url("hallo").is_err());
        assert!(check_url("kein link").is_err());
        assert_eq!(check_url(" HTTP://a.de ").unwrap(), "HTTP://a.de");
    }

    #[test]
    fn page_text_drops_scripts_and_navigation() {
        let page = "<html><title>T &amp; S</title><SCRIPT>x()</script><nav>Menü</NAV><p>Zutaten&nbsp;und so</p>\
                    <header>oben</header><div>Schritt</div><nav>offen";
        assert_eq!(page_title(page), "T & S");
        assert_eq!(page_text(page), "T & S \nZutaten und so \nSchritt offen"); // same as the Python version
    }
}
