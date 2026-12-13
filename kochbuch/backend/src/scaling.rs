//! Scaling, unit conversion and German number formatting for parsed recipes.

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;
use serde_json::Value;

use crate::cooklang::{Block, Ingredient, Item, Meta, Parsed, ingredients_of};
use crate::py;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid regex")
}

// ---------------------------------------------------------------- units

/// alias (lower case) -> canonical unit
pub fn canonical_unit(unit: &str) -> Option<&'static str> {
    Some(match unit.trim().to_lowercase().as_str() {
        "g" | "gr" | "gramm" | "gram" | "grams" | "grammes" => "g",
        "kg" | "kilo" | "kilogramm" | "kilogram" => "kg",
        "mg" => "mg",
        "ml" | "milliliter" | "millilitre" => "ml",
        "cl" => "cl",
        "dl" => "dl",
        "l" | "liter" | "litre" | "ltr" | "ltr." => "l",
        "el" | "el." | "essl." | "esslöffel" | "eßlöffel" => "EL",
        "tl" | "tl." | "teel." | "teelöffel" => "TL",
        "tbsp" | "tbsp." | "tbs" | "tablespoon" | "tablespoons" => "tbsp",
        "tsp" | "tsp." | "teaspoon" | "teaspoons" => "tsp",
        "cup" | "cups" | "c." => "cup",
        "oz" | "ounce" | "ounces" => "oz",
        "fl oz" | "fl. oz" | "fl.oz" | "fluid ounce" | "fluid ounces" => "fl oz",
        "lb" | "lbs" | "pound" | "pounds" => "lb",
        "pint" | "pints" => "pint",
        "quart" | "quarts" => "quart",
        "stick" | "sticks" => "stick",
        _ => return None,
    })
}

/// imperial/US unit -> (metric unit, factor)
fn to_metric(canon: &str) -> Option<(&'static str, f64)> {
    Some(match canon {
        "cup" => ("ml", 236.6),
        "fl oz" => ("ml", 29.57),
        "pint" => ("ml", 473.2),
        "quart" => ("ml", 946.4),
        "oz" => ("g", 28.35),
        "lb" => ("g", 453.6),
        "stick" => ("g", 113.0), // stick of butter
        "tbsp" => ("EL", 1.0),
        "tsp" => ("TL", 1.0),
        _ => return None,
    })
}

fn is_imperial(unit: &str) -> bool {
    canonical_unit(unit).and_then(to_metric).is_some()
}

/// units where amounts are best shown as fractions (½, ¼, ...)
const COUNT_LIKE: &[&str] = &[
    "",
    "EL",
    "TL",
    "tbsp",
    "tsp",
    "cup",
    "stück",
    "stk",
    "stk.",
    "prise",
    "prisen",
    "bund",
    "dose",
    "dosen",
    "pck",
    "pck.",
    "päckchen",
    "packung",
    "zehe",
    "zehen",
    "scheibe",
    "scheiben",
    "msp",
    "msp.",
    "becher",
    "glas",
    "handvoll",
    "stick",
    "zweig",
    "zweige",
    "stange",
    "stangen",
    "tasse",
    "tassen",
    "kugel",
    "kugeln",
    "stücke",
    "spritzer",
    "große",
    "kleine",
    "mittelgroße",
    "cm",
    "blatt",
    "blätter",
    "knolle",
    "knollen",
    "kopf",
    "köpfe",
    "würfel",
    "beutel",
    "flasche",
    "flaschen",
    "tropfen",
    "stiel",
    "stiele",
    "portion",
    "portionen",
];

pub fn convert_to_metric(amount: f64, unit: &str) -> Option<(f64, &'static str)> {
    let (target, factor) = canonical_unit(unit).and_then(to_metric)?;
    Some((amount * factor, target))
}

/// Pick a sensible metric unit size (1500 g -> 1,5 kg, 0,25 l -> 250 ml).
pub fn normalize(amount: f64, unit: &str) -> (f64, String) {
    let (mut amount, mut canon) = (amount, canonical_unit(unit));
    match canon {
        Some("g") if amount >= 1000.0 => return (amount / 1000.0, "kg".into()),
        Some("kg") if amount < 1.0 => return (amount * 1000.0, "g".into()),
        Some("cl") => (amount, canon) = (amount * 10.0, Some("ml")),
        Some("dl") => (amount, canon) = (amount * 100.0, Some("ml")),
        _ => {}
    }
    match canon {
        Some("ml") if amount >= 1000.0 => (amount / 1000.0, "l".into()),
        Some("l") if amount < 1.0 => (amount * 1000.0, "ml".into()),
        Some("ml") => (amount, "ml".into()),
        _ => (amount, unit.into()),
    }
}

// ---------------------------------------------------------------- formatting

const FRACTIONS: [(f64, &str); 7] =
    [(0.25, "¼"), (1.0 / 3.0, "⅓"), (0.5, "½"), (2.0 / 3.0, "⅔"), (0.75, "¾"), (0.0, ""), (1.0, "")];

pub fn decimal(x: f64, places: usize) -> String {
    let mut s = format!("{x:.places$}");
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    s.replace('.', ",")
}

/// German formatting with unit-aware rounding.
pub fn format_number(x: f64, unit: &str) -> String {
    if x <= 0.0 {
        return decimal(x, 2);
    }
    let lower = unit.trim().to_lowercase();
    let canon = canonical_unit(unit).map_or(lower.clone(), str::to_string);
    if COUNT_LIKE.contains(&canon.as_str()) || COUNT_LIKE.contains(&lower.as_str()) {
        let mut whole = x.floor();
        let frac = x - whole;
        let mut best = FRACTIONS[0];
        for f in FRACTIONS {
            if (f.0 - frac).abs() < (best.0 - frac).abs() {
                best = f;
            }
        }
        if (best.0 - frac).abs() <= 0.04 {
            let sym = if best.0 == 1.0 {
                whole += 1.0;
                ""
            } else {
                best.1
            };
            if whole == 0.0 && !sym.is_empty() {
                return sym.into();
            }
            return if sym.is_empty() { format!("{whole:.0}") } else { format!("{whole:.0} {sym}") };
        }
        return decimal(x, 1);
    }
    match canon.as_str() {
        "g" | "ml" | "mg" if x < 10.0 => decimal(py::round(x * 2.0) / 2.0, 1),
        "g" | "ml" | "mg" if x < 100.0 => format!("{:.0}", py::round(x)),
        "g" | "ml" | "mg" => format!("{:.0}", py::round(x / 5.0) * 5.0),
        "kg" | "l" => decimal(x, 2),
        _ if x < 10.0 => decimal(x, if x >= 1.0 { 1 } else { 2 }),
        _ => format!("{:.0}", py::round(x)),
    }
}

/// Amount + unit as display string, e.g. '1 ½ EL', '250 g', '2–3', 'etwas'.
pub fn format_quantity(amount: Option<f64>, amount_max: Option<f64>, amount_text: &str, unit: &str) -> String {
    let amount = match (amount, amount_max) {
        (None, _) => amount_text.to_string(),
        (Some(a), Some(b)) => format!("{}–{}", format_number(a, unit), format_number(b, unit)),
        (Some(a), None) => format_number(a, unit),
    };
    format!("{amount} {unit}").trim().to_string()
}

// ---------------------------------------------------------------- servings & forms

static FIRST_NUMBER: LazyLock<Regex> = LazyLock::new(|| re(r"[0-9]+(?:[.,][0-9]+)?"));

pub fn parse_servings(value: Option<&Value>) -> Option<f64> {
    let v = match value? {
        Value::Number(n) => n.as_f64()?,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::String(s) => FIRST_NUMBER.find(s)?.as_str().replace(',', ".").parse().ok()?,
        _ => return None,
    };
    (v > 0.0).then_some(v)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Form {
    pub shape: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub a: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub b: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub d: Option<f64>,
    pub area: f64,
    pub label: String,
}

static RECT: LazyLock<Regex> = LazyLock::new(|| re(r"([0-9]+(?:\.[0-9]+)?)\s*(?:cm)?\s*[x×*]\s*([0-9]+(?:\.[0-9]+)?)"));
static DIAMETER: LazyLock<Regex> = LazyLock::new(|| re(r"([0-9]+(?:\.[0-9]+)?)"));

/// Parse a baking form: 'rund 26', 'Springform Ø 26 cm', 'eckig 20x30', '20 x 30 cm'.
pub fn parse_form(text: &str) -> Option<Form> {
    let s = text.to_lowercase().replace(',', ".");
    if let Some(m) = RECT.captures(&s) {
        let (a, b): (f64, f64) = (m[1].parse().ok()?, m[2].parse().ok()?);
        return Some(Form {
            shape: "eckig",
            a: Some(a),
            b: Some(b),
            d: None,
            area: a * b,
            label: format!("eckig {} × {} cm", decimal(a, 1), decimal(b, 1)),
        });
    }
    let d: f64 = DIAMETER.captures(&s)?[1].parse().ok()?;
    Some(Form {
        shape: "rund",
        a: None,
        b: None,
        d: Some(d),
        area: std::f64::consts::PI * (d / 2.0).powi(2),
        label: format!("rund Ø {} cm", decimal(d, 1)),
    })
}

fn parse_form_value(value: Option<&Value>) -> Option<Form> {
    py::or(value).and_then(|v| parse_form(&py::py_str(v)))
}

// ---------------------------------------------------------------- time

static CLOCK: LazyLock<Regex> = LazyLock::new(|| re(r"^([0-9]+):([0-9]{1,2})$"));
static PLAIN: LazyLock<Regex> = LazyLock::new(|| re(r"^[0-9]+(?:\.[0-9]+)?$"));
static PARTS: LazyLock<Regex> = LazyLock::new(|| re(r"([0-9]+(?:\.[0-9]+)?)\s*([a-zäöü]+)"));

fn starts_with_any(s: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|p| s.starts_with(p))
}

/// Minutes from '1h 30min', '90 min', '1:30', '1 Std. 15 Min.', '45' or a number.
pub fn parse_duration(value: Option<&Value>) -> Option<i64> {
    let s = match value? {
        Value::Null => return None,
        Value::String(s) if s.is_empty() => return None,
        Value::Number(n) => return Some(py::round(n.as_f64()?) as i64),
        Value::Bool(b) => return Some(i64::from(*b)),
        v => py::py_str(v).trim().to_lowercase().replace(',', "."),
    };
    if let Some(m) = CLOCK.captures(&s) {
        return Some(m[1].parse::<i64>().ok()? * 60 + m[2].parse::<i64>().ok()?);
    }
    if PLAIN.is_match(&s) {
        return Some(py::round(s.parse().ok()?) as i64);
    }
    let mut total = 0.0;
    let mut found = false;
    for m in PARTS.captures_iter(&s) {
        let n: f64 = m[1].parse().unwrap_or(0.0);
        let unit = &m[2];
        if starts_with_any(unit, &["h", "std", "stu"]) {
            total += n * 60.0;
        } else if unit.starts_with('m') {
            total += n;
        } else if starts_with_any(unit, &["d", "tag"]) {
            total += n * 1440.0;
        } else if unit.starts_with('s') {
            total += n / 60.0;
        } else {
            continue;
        }
        found = true;
    }
    found.then(|| py::round(total) as i64)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Times {
    pub active: Option<i64>,
    pub cook: Option<i64>,
    pub total: Option<i64>,
}

/// Working, cooking and total time in minutes.
///
/// Uses the Cooklang canonical keys `prep time` (Arbeitszeit), `cook time` (Koch-/Backzeit) and
/// `time required` (Gesamtzeit); older keys `active time`/`total time`/`duration` are read as
/// aliases. Without an explicit total, total = prep + cook.
pub fn recipe_times(meta: &Meta) -> Times {
    let first = |keys: &[&str]| {
        keys.iter()
            .map(|k| meta.get(*k))
            .find(|v| !matches!(v, None | Some(Value::Null)) && *v != Some(&Value::String(String::new())))
            .and_then(parse_duration)
    };
    let active = first(&["prep time", "active time"]);
    let cook = first(&["cook time"]);
    let mut total = first(&["time required", "total time", "duration"]);
    if total.is_none() && (active.is_some() || cook.is_some()) {
        total = Some(active.unwrap_or(0) + cook.unwrap_or(0));
    }
    Times { active, cook, total }
}

pub fn format_duration(minutes: Option<i64>) -> String {
    let Some(minutes) = minutes else { return String::new() };
    if minutes < 60 {
        return format!("{minutes} Min.");
    }
    let (h, m) = (minutes.div_euclid(60), minutes.rem_euclid(60));
    if m == 0 { format!("{h} Std.") } else { format!("{h} Std. {m} Min.") }
}

/// German short label for timer units ('minutes' -> 'Min.', 'hours' -> 'Std.').
fn time_unit_label(unit: &str, amount: Option<f64>, amount_max: Option<f64>) -> String {
    let u = unit.trim().to_lowercase();
    let u = u.trim_end_matches('.');
    if u.is_empty() || (u.starts_with('m') && !u.starts_with("ms")) {
        return "Min.".into();
    }
    if starts_with_any(u, &["h", "std", "stu"]) {
        return "Std.".into();
    }
    if u.starts_with('s') {
        return "Sek.".into();
    }
    if starts_with_any(u, &["d", "tag"]) {
        return if amount_max.or(amount) == Some(1.0) { "Tag".into() } else { "Tage".into() };
    }
    unit.into()
}

/// Timer duration in German, e.g. '10 Min.', '60–75 Min.', '1 ½ Std.'.
pub fn format_timer(amount: Option<f64>, amount_max: Option<f64>, amount_text: &str, unit: &str) -> String {
    let label = time_unit_label(unit, amount, amount_max);
    let Some(amount) = amount else {
        return if amount_text.is_empty() { String::new() } else { format!("{amount_text} {label}").trim().into() };
    };
    let mut num = format_number(amount, "Stück");
    if let Some(max) = amount_max {
        num = format!("{num}–{}", format_number(max, "Stück"));
    }
    format!("{num} {label}")
}

pub fn timer_minutes(amount: Option<f64>, unit: &str) -> Option<f64> {
    let amount = amount?;
    let unit = if unit.is_empty() { "min".to_string() } else { unit.to_lowercase() };
    Some(if starts_with_any(&unit, &["h", "std", "stu"]) {
        amount * 60.0
    } else if unit.starts_with('s') {
        amount / 60.0
    } else if starts_with_any(&unit, &["d", "tag"]) {
        amount * 1440.0
    } else {
        amount
    })
}

// ---------------------------------------------------------------- temperatures

static FAHRENHEIT: LazyLock<Regex> = LazyLock::new(|| re(r"([0-9]{2,3})\s*°?\s*F([^\p{L}\p{N}_]|$)"));

pub fn fahrenheit_to_celsius_text(text: &str) -> String {
    FAHRENHEIT
        .replace_all(text, |m: &regex::Captures| {
            let c = (m[1].parse::<f64>().unwrap_or(0.0) - 32.0) * 5.0 / 9.0;
            format!("{:.0} °C{}", py::round(c / 5.0) * 5.0, &m[2]) // m[2] stands in for Python's `\b`
        })
        .into_owned()
}

/// True if any amount uses US/imperial units or the text mentions °F.
pub fn has_imperial(parsed: &Parsed) -> bool {
    crate::cooklang::step_items(&parsed.blocks).any(|item| match item {
        Item::Ingredient(i) => is_imperial(&i.unit),
        Item::Text { value } => FAHRENHEIT.is_match(value),
        _ => false,
    })
}

// ---------------------------------------------------------------- scaling

fn scale_item(item: &mut Ingredient, factor: f64, metric: bool) {
    let (mut amount, mut amount_max, mut unit) = (item.amount, item.amount_max, item.unit.clone());
    let mut changed = false;
    if let Some(a) = amount
        && !item.fixed
        && factor != 1.0
    {
        amount = Some(a * factor);
        amount_max = amount_max.map(|m| m * factor);
        changed = true;
    }
    if let Some(a) = amount
        && metric
        && let Some((converted, target)) = convert_to_metric(a, &unit)
    {
        let ratio = if a != 0.0 { converted / a } else { 0.0 };
        amount = Some(converted);
        unit = target.into();
        amount_max = amount_max.map(|m| m * ratio);
        changed = true;
    }
    if let Some(a) = amount
        && changed
    {
        let (new_amount, new_unit) = normalize(a, &unit);
        if a != 0.0 {
            amount_max = amount_max.map(|m| m * (new_amount / a));
        }
        amount = Some(new_amount);
        unit = new_unit;
    }
    item.quantity = Some(format_quantity(amount, amount_max, &item.amount_text, &unit));
    (item.amount, item.amount_max, item.unit) = (amount, amount_max, unit);
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScalingInfo {
    pub factor: f64,
    pub base_servings: Option<f64>,
    pub servings: Option<f64>,
    pub base_form: Option<Form>,
    pub form: Option<Form>,
    pub metric: bool,
}

#[derive(Debug, Clone)]
pub struct Scaled {
    pub metadata: Meta,
    pub blocks: Vec<Block>,
    pub scaling: ScalingInfo,
    pub ingredients: Vec<Aggregated>,
}

/// Return a scaled copy plus scaling info.
///
/// `form` (target baking form) wins over `servings`; both scale all non-fixed ingredient
/// amounts by the same factor.
pub fn scale_recipe(parsed: &Parsed, servings: Option<f64>, form: Option<&str>, metric: bool) -> Scaled {
    let meta = parsed.metadata.clone();
    let base_servings = parse_servings(meta.get("servings"));
    let base_form = parse_form_value(meta.get("form"));
    let target_form = form.filter(|f| !f.is_empty()).and_then(parse_form);

    let factor = match (&target_form, &base_form, servings.filter(|s| *s != 0.0), base_servings) {
        (Some(t), Some(b), _, _) => t.area / b.area,
        (_, _, Some(s), Some(b)) => s / b,
        _ => 1.0,
    };

    let mut blocks = parsed.blocks.clone();
    for block in &mut blocks {
        let Block::Step { items, .. } = block else { continue };
        for item in items {
            match item {
                Item::Ingredient(i) => scale_item(i, factor, metric),
                Item::Timer(t) => t.quantity = Some(format_timer(t.amount, t.amount_max, &t.amount_text, &t.unit)),
                Item::Text { value } if metric => *value = fahrenheit_to_celsius_text(value),
                _ => {}
            }
        }
    }

    let ingredients = aggregate_ingredients(ingredients_of(&blocks).map(AggInput::from));
    Scaled {
        metadata: meta,
        scaling: ScalingInfo {
            factor,
            base_servings,
            servings: base_servings.map(|b| b * factor),
            form: target_form.or_else(|| base_form.clone()),
            base_form,
            metric,
        },
        blocks,
        ingredients,
    }
}

/// What `aggregate_ingredients` needs from an ingredient.
#[derive(Debug, Clone, PartialEq)]
pub struct AggInput {
    pub name: String,
    pub amount: Option<f64>,
    pub amount_max: Option<f64>,
    pub amount_text: String,
    pub unit: String,
    pub note: String,
    pub optional: bool,
}

impl From<&Ingredient> for AggInput {
    fn from(i: &Ingredient) -> Self {
        AggInput {
            name: i.name.clone(),
            amount: i.amount,
            amount_max: i.amount_max,
            amount_text: i.amount_text.clone(),
            unit: i.unit.clone(),
            note: i.note.clone(),
            optional: i.optional,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Aggregated {
    pub name: String,
    pub amount: Option<f64>,
    pub amount_max: Option<f64>,
    pub amount_text: String,
    pub unit: String,
    pub notes: Vec<String>,
    pub optional: bool,
    pub quantity: String,
}

/// Combine equal ingredients (same name and unit) across steps.
pub fn aggregate_ingredients(items: impl IntoIterator<Item = AggInput>) -> Vec<Aggregated> {
    let mut merged: Vec<((String, String), Aggregated)> = Vec::new();
    for item in items {
        let item = to_base_unit(item);
        let unit_key = canonical_unit(&item.unit).map_or_else(|| item.unit.trim().to_lowercase(), str::to_string);
        let key = (item.name.trim().to_lowercase(), unit_key);
        if let Some((_, entry)) = merged.iter_mut().find(|(k, _)| *k == key) {
            if let (Some(a), Some(b), None, None) = (entry.amount, item.amount, entry.amount_max, item.amount_max) {
                entry.amount = Some(a + b);
            } // otherwise "etwas" + "etwas" stays "etwas", ranges are not added up
            if !item.note.is_empty() && !entry.notes.contains(&item.note) {
                entry.notes.push(item.note);
            }
            entry.optional = entry.optional && item.optional;
        } else {
            let notes = if item.note.is_empty() { vec![] } else { vec![item.note] };
            merged.push((
                key,
                Aggregated {
                    name: item.name,
                    amount: item.amount,
                    amount_max: item.amount_max,
                    amount_text: item.amount_text,
                    unit: item.unit,
                    notes,
                    optional: item.optional,
                    quantity: String::new(),
                },
            ));
        }
    }
    merged
        .into_iter()
        .map(|(_, mut e)| {
            if let Some(a) = e.amount
                && matches!(canonical_unit(&e.unit), Some("g" | "ml"))
            {
                let (new_amount, new_unit) = normalize(a, &e.unit);
                if a != 0.0 {
                    e.amount_max = e.amount_max.map(|m| m * new_amount / a);
                }
                (e.amount, e.unit) = (Some(new_amount), new_unit);
            }
            e.quantity = format_quantity(e.amount, e.amount_max, &e.amount_text, &e.unit);
            e
        })
        .collect()
}

/// kg -> g and l/cl/dl -> ml so that '500 g' and '1 kg' merge.
fn to_base_unit(mut item: AggInput) -> AggInput {
    let (unit, f) = match canonical_unit(&item.unit) {
        Some("kg") => ("g", 1000.0),
        Some("l") => ("ml", 1000.0),
        Some("cl") => ("ml", 10.0),
        Some("dl") => ("ml", 100.0),
        _ => return item,
    };
    let Some(amount) = item.amount else { return item };
    item.unit = unit.into();
    item.amount = Some(amount * f);
    item.amount_max = item.amount_max.map(|m| m * f);
    item
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cooklang::parse;
    use serde_json::json;

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9 * b.abs().max(1.0)
    }

    #[test]
    fn format_numbers() {
        let cases = [
            (250.0, "g", "250"),
            (252.0, "g", "250"),
            (37.4, "g", "37"),
            (7.3, "g", "7,5"),
            (1.25, "kg", "1,25"),
            (0.5, "EL", "½"),
            (1.5, "EL", "1 ½"),
            (2.0, "", "2"),
            (0.33, "TL", "⅓"),
            (0.98, "Stück", "1"),
            (1.4, "", "1,4"),
            (3.0, "Prise", "3"),
            // count-like units use fractions
            (1.5, "Zehen", "1 ½"),
            (0.5, "Stange", "½"),
            (1.5, "Tassen", "1 ½"),
            (2.25, "cm", "2 ¼"),
            (0.75, "Kugel", "¾"),
            // Python rounds ties to even
            (12.5, "g", "12"),
            (2.5, "", "2 ½"),
            (2.5, "Grad", "2,5"),
            (12.5, "Grad", "12"),
        ];
        for (x, unit, expected) in cases {
            assert_eq!(format_number(x, unit), expected, "{x} {unit}");
        }
    }

    #[test]
    fn normalize_units() {
        let cases = [
            (1500.0, "g", (1.5, "kg")),
            (0.25, "l", (250.0, "ml")),
            (0.5, "kg", (500.0, "g")),
            (5.0, "cl", (50.0, "ml")),
            (2.0, "EL", (2.0, "EL")),
            (1200.0, "ml", (1.2, "l")),
        ];
        for (amount, unit, (ea, eu)) in cases {
            let (a, u) = normalize(amount, unit);
            assert!(approx(a, ea) && u == eu, "{amount} {unit} -> {a} {u}");
        }
    }

    #[test]
    fn parse_durations() {
        let cases = [
            (json!("1h 30min"), Some(90)),
            (json!("90 min"), Some(90)),
            (json!("1:30"), Some(90)),
            (json!("1 Std. 15 Min."), Some(75)),
            (json!("45"), Some(45)),
            (json!(20), Some(20)),
            (json!("2 Stunden"), Some(120)),
            (json!(""), None),
            (json!("bald"), None),
            (json!("1,5 h"), Some(90)),
        ];
        for (v, expected) in cases {
            assert_eq!(parse_duration(Some(&v)), expected, "{v}");
        }
    }

    #[test]
    fn format_durations() {
        assert_eq!(format_duration(Some(45)), "45 Min.");
        assert_eq!(format_duration(Some(90)), "1 Std. 30 Min.");
        assert_eq!(format_duration(Some(120)), "2 Std.");
        assert_eq!(format_duration(None), "");
    }

    #[test]
    fn servings_and_forms() {
        assert_eq!(parse_servings(Some(&json!("12 Stücke"))), Some(12.0));
        assert_eq!(parse_servings(Some(&json!(4))), Some(4.0));
        assert_eq!(parse_servings(Some(&json!("viele"))), None);
        let round26 = parse_form("Springform rund Ø 26 cm").unwrap();
        assert_eq!((round26.shape, round26.d), ("rund", Some(26.0)));
        assert!(approx(round26.area, std::f64::consts::PI * 169.0));
        let rect = parse_form("eckig 20 x 30 cm").unwrap();
        assert_eq!((rect.shape, rect.area), ("eckig", 600.0));
        assert_eq!(parse_form_value(Some(&json!(""))), None);
    }

    const RECIPE: &str = "---\ntitle: T\nservings: 4\nform: rund 26\n---\n\nNimm @Mehl{200%g}, @Salz{=1%Prise}, @Eier{3}, @Milch{0,5%l} und @Zucker{etwas}.\n\nDann noch @Mehl{50%g} und ~{10%min} warten bei 350°F.\n";

    fn quantities(out: &Scaled) -> Vec<(String, String)> {
        out.ingredients.iter().map(|i| (i.name.clone(), i.quantity.clone())).collect()
    }

    fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    fn first_step_items(out: &Scaled) -> &[Item] {
        match &out.blocks[0] {
            Block::Step { items, .. } => items,
            _ => panic!("no step"),
        }
    }

    #[test]
    fn scale_by_servings() {
        let out = scale_recipe(&parse(RECIPE).unwrap(), Some(6.0), None, false);
        assert_eq!(out.scaling.factor, 1.5);
        assert_eq!(out.scaling.servings, Some(6.0));
        assert_eq!(
            quantities(&out),
            pairs(&[("Mehl", "375 g"), ("Salz", "1 Prise"), ("Eier", "4 ½"), ("Milch", "750 ml"), ("Zucker", "etwas")])
        );
        // inline step quantities are scaled too
        let inline: Vec<_> = first_step_items(&out)
            .iter()
            .filter_map(|i| if let Item::Ingredient(x) = i { x.quantity.clone() } else { None })
            .collect();
        assert_eq!(inline, ["300 g", "1 Prise", "4 ½", "750 ml", "etwas"]);
    }

    #[test]
    fn scale_by_form_area() {
        let out = scale_recipe(&parse(RECIPE).unwrap(), None, Some("rund 18"), false);
        assert!(approx(out.scaling.factor, (18.0f64 / 26.0).powi(2)));
        assert_eq!(out.scaling.form.as_ref().unwrap().d, Some(18.0));
        let eggs = out.ingredients.iter().find(|i| i.name == "Eier").unwrap();
        assert!(approx(eggs.amount.unwrap(), 3.0 * (18.0f64 / 26.0).powi(2)));
    }

    #[test]
    fn form_from_round_to_rect() {
        let out = scale_recipe(&parse(RECIPE).unwrap(), None, Some("20x30"), false);
        assert!(approx(out.scaling.factor, 600.0 / (std::f64::consts::PI * 169.0)));
    }

    #[test]
    fn no_scaling_keeps_original_text() {
        let out = scale_recipe(&parse(RECIPE).unwrap(), None, None, false);
        let milk = first_step_items(&out)
            .iter()
            .find_map(|i| if let Item::Ingredient(x) = i { (x.name == "Milch").then_some(x) } else { None })
            .unwrap();
        assert_eq!(milk.quantity.as_deref(), Some("0,5 l"));
        assert_eq!(out.scaling.factor, 1.0);
    }

    #[test]
    fn metric_conversion_and_fahrenheit() {
        let src = "---\ntitle: P\nservings: 2\n---\n\n@flour{1 1/2%cups}, @butter{1%stick}, @sugar{2%tbsp}, @meat{1%lb}. Bake at 350°F.";
        let out = scale_recipe(&parse(src).unwrap(), None, None, true);
        assert_eq!(
            quantities(&out),
            pairs(&[("flour", "355 ml"), ("butter", "115 g"), ("sugar", "2 EL"), ("meat", "455 g")])
        );
        let text: String = first_step_items(&out)
            .iter()
            .filter_map(|i| if let Item::Text { value } = i { Some(value.as_str()) } else { None })
            .collect();
        assert!(text.contains("175 °C"), "{text}");
    }

    #[test]
    fn aggregate_merges_kg_and_g() {
        let parsed = parse("---\ntitle: X\n---\n\n@Mehl{500%g} und @Mehl{1%kg} und @mehl{}").unwrap();
        let agg = aggregate_ingredients(ingredients_of(&parsed.blocks).map(AggInput::from));
        assert_eq!(agg[0].quantity, "1,5 kg");
        assert_eq!(agg.len(), 2); // the one without amount stays separate
    }

    #[test]
    fn range_scaling() {
        let out =
            scale_recipe(&parse("---\ntitle: X\nservings: 2\n---\n\n@Eier{2-3}").unwrap(), Some(4.0), None, false);
        assert_eq!(out.ingredients[0].quantity, "4–6");
    }

    #[test]
    fn fahrenheit_text() {
        assert_eq!(fahrenheit_to_celsius_text("bei 400 °F backen"), "bei 205 °C backen");
    }

    #[test]
    fn recipe_times_canonical_keys_and_aliases() {
        let t = |v: Value| recipe_times(v.as_object().unwrap());
        let times = |a, c, tot| Times { active: a, cook: c, total: tot };
        assert_eq!(t(json!({"prep time": "35 min", "cook time": "85 min"})), times(Some(35), Some(85), Some(120)));
        assert_eq!(t(json!({"prep time": "30 min"})), times(Some(30), None, Some(30)));
        assert_eq!(
            t(json!({"prep time": "30 min", "cook time": "1 h", "time required": "1 Tag"})),
            times(Some(30), Some(60), Some(1440))
        );
        assert_eq!(t(json!({"active time": "10", "total time": "1h"})), times(Some(10), None, Some(60)));
        assert_eq!(t(json!({})), times(None, None, None));
    }

    #[test]
    fn german_timers() {
        let cases = [
            (10.0, None, "minutes", "10 Min."),
            (60.0, Some(75.0), "minutes", "60–75 Min."),
            (1.0, None, "hour", "1 Std."),
            (1.5, None, "hours", "1 ½ Std."),
            (30.0, None, "seconds", "30 Sek."),
            (1.0, None, "days", "1 Tag"),
            (2.0, None, "Tage", "2 Tage"),
            (20.0, None, "Minuten", "20 Min."),
            (5.0, None, "", "5 Min."),
        ];
        for (a, max, unit, expected) in cases {
            assert_eq!(format_timer(Some(a), max, "", unit), expected);
        }
        let out = scale_recipe(&parse("---\ntitle: T\n---\n\nBacken ~{60-75%minutes}.").unwrap(), None, None, false);
        let timer = first_step_items(&out).iter().find_map(|i| if let Item::Timer(t) = i { Some(t) } else { None });
        assert_eq!(timer.unwrap().quantity.as_deref(), Some("60–75 Min."));
    }
}
