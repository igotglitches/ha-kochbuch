//! Small helpers that keep Python's semantics where recipe files and API answers depend on them
//! (truthiness of metadata values, `str()`, `casefold()`, banker's rounding).

use serde_json::Value;

/// Python truthiness of a JSON/YAML value.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// `x or default` for an optional value.
pub fn or(v: Option<&Value>) -> Option<&Value> {
    v.filter(|v| truthy(v))
}

/// Python `str()` of a scalar value.
pub fn py_str(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() => float_repr(f),
            _ => n.to_string(),
        },
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Python `repr(float)`: shortest round-trip digits, exponent form outside 1e-4..1e16.
pub fn float_repr(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf" } else { "-inf" }.into();
    }
    let sci = format!("{f:e}");
    let (mantissa, exp) = sci.split_once('e').expect("exponent form");
    let exp: i32 = exp.parse().expect("integer exponent");
    if (-4..16).contains(&exp) {
        let s = f.to_string();
        if s.contains('.') { s } else { format!("{s}.0") }
    } else {
        format!("{mantissa}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs())
    }
}

/// Python `str(value or "")`.
pub fn str_or_empty(v: Option<&Value>) -> String {
    or(v).map(py_str).unwrap_or_default()
}

/// Python `str.casefold()` for the cases that occur in German and English text.
pub fn casefold(s: &str) -> String {
    s.to_lowercase().replace('ß', "ss").replace('ς', "σ")
}

/// Python `round()`: ties go to the even neighbour.
pub fn round(x: f64) -> f64 {
    x.round_ties_even()
}

/// Python `s[:n]` on characters.
pub fn truncate_chars(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}

/// Python `secrets.token_hex(n)`.
pub fn token_hex(n: usize) -> String {
    let mut buf = vec![0u8; n];
    getrandom::fill(&mut buf).expect("system random source");
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

/// Python `html.unescape`.
pub fn unescape(s: &str) -> String {
    html_escape::decode_html_entities(s).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn python_semantics() {
        assert!(!truthy(&json!(0)) && !truthy(&json!("")) && !truthy(&json!([])) && truthy(&json!("x")));
        assert_eq!(py_str(&json!(4.0)), "4.0");
        assert_eq!(py_str(&json!(4)), "4");
        assert_eq!([1e16, 1.5e-5, 0.0001, -0.0, 0.1].map(float_repr), ["1e+16", "1.5e-05", "0.0001", "-0.0", "0.1"]);
        assert_eq!(casefold("Groß"), "gross");
        assert_eq!((round(2.5), round(3.5), round(-0.5)), (2.0, 4.0, -0.0));
        assert_eq!(truncate_chars("Grüße", 3), "Grü");
        assert_eq!(token_hex(8).len(), 16);
    }
}
