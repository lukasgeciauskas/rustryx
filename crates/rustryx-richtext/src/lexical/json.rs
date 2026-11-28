//! JSON the way Lexical writes and reads it: JSON.stringify's exact output
//! (key order kept, JavaScript number formatting) and the coercion helpers
//! the generated importers use (num, numC, numK).
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): lexical/src/LexicalGeneratedJSON.ts
//! (num, numC), @lexical/list/src/LexicalListGeneratedJSON.ts (numK).

use serde_json::Value;

use rustryx_theme::authoring::js::js_number_to_string;

/// JSON.stringify(value) for a serde_json value: object keys in insertion
/// order, numbers as JavaScript prints them, strings escaped as JavaScript
/// escapes them.
pub fn stringify(value: &Value) -> String {
    let mut out = String::new();
    write_value(&mut out, value);
    out
}

fn write_value(out: &mut String, value: &Value) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                if i.unsigned_abs() < (1u64 << 53) {
                    out.push_str(&i.to_string());
                } else {
                    out.push_str(&js_number_to_string(i as f64));
                }
            } else if let Some(u) = n.as_u64() {
                out.push_str(&js_number_to_string(u as f64));
            } else {
                let f = n.as_f64().unwrap_or(f64::NAN);
                if f.is_finite() {
                    out.push_str(&js_number_to_string(f));
                } else {
                    out.push_str("null");
                }
            }
        }
        Value::String(s) => write_string(out, s),
        Value::Array(a) => {
            out.push('[');
            for (i, v) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(out, v);
            }
            out.push(']');
        }
        Value::Object(m) => {
            out.push('{');
            for (i, (k, v)) in m.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(out, k);
                out.push(':');
                write_value(out, v);
            }
            out.push('}');
        }
    }
}

/// JSON.stringify of a string.
pub fn write_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// A JSON number for an f64: an integer value when it is one, as JavaScript
/// has a single number type.
pub fn number(n: f64) -> Value {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
        if n == 0.0 {
            return Value::from(0i64);
        }
        Value::from(n as i64)
    } else if n.is_finite() {
        serde_json::Number::from_f64(n)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    } else {
        Value::Null
    }
}

fn is_json_number(s: &str) -> bool {
    // /^-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?$/
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && b[i] == b'-' {
        i += 1;
    }
    if i >= b.len() {
        return false;
    }
    if b[i] == b'0' {
        i += 1;
    } else if b[i].is_ascii_digit() {
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
    } else {
        return false;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return false;
        }
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return false;
        }
    }
    i == b.len()
}

/// num(v, d): a finite number, or a string in JSON number syntax, else d.
pub fn num(v: Option<&Value>, d: f64) -> f64 {
    match v {
        Some(Value::Number(n)) => {
            let f = n.as_f64().unwrap_or(d);
            if f.is_finite() { f } else { d }
        }
        Some(Value::String(s)) if is_json_number(s) => match s.parse::<f64>() {
            Ok(f) if f.is_finite() => f,
            _ => d,
        },
        _ => d,
    }
}

/// numC(v, d, min, max, integer): num, then d when out of range or not an
/// integer as required.
pub fn num_c(v: Option<&Value>, d: f64, min: f64, max: f64, integer: bool) -> f64 {
    let n = num(v, d);
    if n >= min && n <= max && (!integer || n.fract() == 0.0) {
        n
    } else {
        d
    }
}

/// numK(v, d, min, max, integer): num, d when not finite or not an integer,
/// else clamped to [min, max].
pub fn num_k(v: Option<&Value>, d: f64, min: f64, max: f64, integer: bool) -> f64 {
    let n = num(v, f64::NAN);
    if !n.is_finite() || (integer && n.fract() != 0.0) {
        return d;
    }
    n.clamp(min, max)
}

/// JavaScript's ToUint32 of a number (how bit operations read a stored format).
pub fn to_u32(n: f64) -> u32 {
    if !n.is_finite() {
        return 0;
    }
    let t = n.trunc();
    let m = t.rem_euclid(4_294_967_296.0);
    m as u32
}

/// A string field: the string, or None for anything else.
pub fn string_of(v: Option<&Value>) -> Option<&str> {
    match v {
        Some(Value::String(s)) => Some(s),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stringify_matches_javascript() {
        let mut m = serde_json::Map::new();
        m.insert("b".into(), Value::from(1));
        m.insert(
            "a".into(),
            Value::Array(vec![
                Value::from(1.5),
                number(-0.0),
                Value::from(1e21),
                Value::from("x\n\u{1}"),
            ]),
        );
        m.insert("c".into(), Value::Null);
        let expected = format!(
            "{{\"b\":1,\"a\":[1.5,0,1e+21,\"x\\n\\{}0001\"],\"c\":null}}",
            'u'
        );
        assert_eq!(stringify(&Value::Object(m)), expected);
    }

    #[test]
    fn num_helpers() {
        assert_eq!(num(Some(&Value::from("12")), 0.0), 12.0);
        assert_eq!(num(Some(&Value::from("1.")), 7.0), 7.0);
        assert_eq!(
            num_c(Some(&Value::from(1.5)), 0.0, 0.0, f64::INFINITY, true),
            0.0
        );
        assert_eq!(num_k(Some(&Value::from(500)), 0.0, 0.0, 128.0, true), 128.0);
    }
}
