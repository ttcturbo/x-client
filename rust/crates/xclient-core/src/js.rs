//! JavaScript value semantics the Node code relies on, so ported logic gives the same answers.
//!
//! Examples of where plain Rust differs: `Number(null)` is 0 in JS, `JSON.stringify(1.0)` is
//! `1`, `String([1, null])` is `"1,"`, and `trimEnd()` also strips U+FEFF.

use serde_json::Value;

/// JS `WhiteSpace` + `LineTerminator` (what `trim()`/`trimEnd()` strip).
pub fn is_js_whitespace(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

/// JS line terminators: where `^`/`$` match in a multiline regex and where `.` stops.
pub fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

pub fn trim_end(s: &str) -> &str {
    s.trim_end_matches(is_js_whitespace)
}

pub fn trim(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

/// `Number(x)`. `None` stands for `undefined`.
pub fn to_number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => string_to_number(s),
        Some(v @ Value::Array(_)) => string_to_number(&to_string(v)),
        Some(Value::Object(_)) => f64::NAN,
    }
}

/// `Number(string)`: whitespace-trimmed, empty is 0, hex/octal/binary prefixes, `Infinity`.
pub fn string_to_number(s: &str) -> f64 {
    let s = trim(s);
    if s.is_empty() {
        return 0.0;
    }
    match s {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    for (prefix, radix) in [("0x", 16), ("0X", 16), ("0o", 8), ("0O", 8), ("0b", 2), ("0B", 2)] {
        if let Some(digits) = s.strip_prefix(prefix) {
            if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
                return f64::NAN;
            }
            return digits
                .chars()
                .fold(0.0, |acc, c| acc * f64::from(radix) + f64::from(c.to_digit(radix).unwrap()));
        }
    }
    if !is_decimal_literal(s) {
        return f64::NAN;
    }
    s.parse::<f64>().unwrap_or(f64::NAN)
}

/// `[+-]? (digits [. digits?] | . digits) ([eE] [+-]? digits)?`
fn is_decimal_literal(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let int_start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let int_digits = i - int_start;
    let mut frac_digits = 0;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let frac_start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        frac_digits = i - frac_start;
    }
    if int_digits + frac_digits == 0 {
        return false;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        let exp_start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == exp_start {
            return false;
        }
    }
    i == b.len()
}

/// `Number.prototype.toString()` for a double (shortest round-trip digits, JS layout rules).
pub fn number_to_string(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x == 0.0 {
        return "0".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    if x < 0.0 {
        return format!("-{}", number_to_string(-x));
    }
    // Rust's `{:e}` gives the shortest round-trip digits, e.g. "1.2345e3".
    let sci = format!("{x:e}");
    let (mantissa, exp) = sci.split_once('e').unwrap();
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i32;
    let n = exp.parse::<i32>().unwrap() + 1;
    if k <= n && n <= 21 {
        format!("{digits}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat((-n) as usize))
    } else {
        let e = n - 1;
        let sign = if e < 0 { '-' } else { '+' };
        if k == 1 {
            format!("{digits}e{sign}{}", e.abs())
        } else {
            format!("{}.{}e{sign}{}", &digits[..1], &digits[1..], e.abs())
        }
    }
}

/// `String(x)`.
pub fn to_string(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        // Array.prototype.join: null/undefined elements become "".
        Value::Array(items) => items
            .iter()
            .map(|item| if item.is_null() { String::new() } else { to_string(item) })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// `JSON.stringify(v)` / `JSON.stringify(v, null, indent)`.
pub fn stringify(v: &Value, indent: usize) -> String {
    let mut out = String::new();
    write_json(&mut out, v, indent, 0);
    out
}

pub fn stringify_strings(items: &[String]) -> String {
    let mut out = String::from("[");
    for (i, s) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_json_string(&mut out, s);
    }
    out.push(']');
    out
}

fn write_json(out: &mut String, v: &Value, indent: usize, depth: usize) {
    let newline = |out: &mut String, depth: usize| {
        if indent > 0 {
            out.push('\n');
            out.push_str(&" ".repeat(indent * depth));
        }
    };
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            let x = n.as_f64().unwrap_or(f64::NAN);
            out.push_str(&if x.is_finite() { number_to_string(x) } else { "null".into() });
        }
        Value::String(s) => write_json_string(out, s),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(out, depth + 1);
                write_json(out, item, indent, depth + 1);
            }
            newline(out, depth);
            out.push(']');
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, key) in object_keys(map).into_iter().enumerate() {
                let item = &map[key.as_str()];
                if i > 0 {
                    out.push(',');
                }
                newline(out, depth + 1);
                write_json_string(out, &key);
                out.push(':');
                if indent > 0 {
                    out.push(' ');
                }
                write_json(out, item, indent, depth + 1);
            }
            newline(out, depth);
            out.push('}');
        }
    }
}

fn write_json_string(out: &mut String, s: &str) {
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
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Whether `key` is an array index ("0", "42"; not "01" or "-1"). JS lists those first.
fn is_array_index(key: &str) -> bool {
    !key.is_empty()
        && key.bytes().all(|b| b.is_ascii_digit())
        && (key == "0" || !key.starts_with('0'))
        && key.parse::<u64>().is_ok_and(|n| n < u64::from(u32::MAX))
}

/// `Object.keys(obj)` order: integer-like keys ascending, then the rest in insertion order.
pub fn object_keys(map: &serde_json::Map<String, Value>) -> Vec<String> {
    let mut index: Vec<&String> = map.keys().filter(|k| is_array_index(k)).collect();
    index.sort_by_key(|k| k.parse::<u64>().unwrap());
    index
        .into_iter()
        .chain(map.keys().filter(|k| !is_array_index(k)))
        .cloned()
        .collect()
}

/// JS truthiness. `None` is `undefined`.
pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `String(v || '')`
pub fn or_empty(v: Option<&Value>) -> String {
    if truthy(v) { to_string(v.unwrap()) } else { String::new() }
}

/// `${v}` in a template string: like `String(v)`, and `undefined` for a missing value.
pub fn template(v: Option<&Value>) -> String {
    v.map_or_else(|| "undefined".into(), to_string)
}

/// `str.length`: UTF-16 code units, so an emoji counts as 2.
pub fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// `str.slice(0, n)` in UTF-16 units, never splitting a character in two.
pub fn utf16_prefix(s: &str, n: usize) -> &str {
    let mut units = 0;
    for (i, c) in s.char_indices() {
        units += c.len_utf16();
        if units > n {
            return &s[..i];
        }
    }
    s
}

/// `text.split(/\r?\n/)`: a `\r` is only removed when a `\n` follows it, so a stray `\r`
/// at the very end stays part of the last line.
pub fn split_crlf(text: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = text.split('\n').collect();
    let last = parts.len() - 1;
    for p in &mut parts[..last] {
        *p = p.strip_suffix('\r').unwrap_or(p);
    }
    parts
}

/// JS `\s` as a class body.
const JS_WS: &str = r"\t\n\x0B\x0C\r \u{a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}";

/// Compile a JavaScript regex (no `u` flag) with JS meaning in Rust's engine: `\d` is ASCII,
/// `\s` is JS whitespace, `.` stops at all four line terminators, and `/i` folds ASCII letters
/// only (Rust's Unicode folding would also match `ſ` for `s` and the Kelvin sign for `k`).
/// Both engines pick the same leftmost-first match, so captures line up.
pub fn regex(pattern: &str, ignore_case: bool) -> regex::Regex {
    let mut out = String::new();
    let mut in_class = false;
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let e = chars.next().expect("dangling escape");
                match (e, in_class) {
                    ('d', false) => out.push_str("[0-9]"),
                    ('d', true) => out.push_str("0-9"),
                    ('s', false) => out.push_str(&format!("[{JS_WS}]")),
                    ('s', true) => out.push_str(JS_WS),
                    ('S', false) => out.push_str(&format!("[^{JS_WS}]")),
                    ('D' | 'S' | 'w' | 'W' | 'b' | 'B', _) => panic!("\\{e} not supported by js::regex"),
                    _ => {
                        out.push('\\');
                        out.push(e);
                    }
                }
            }
            '[' if !in_class => {
                in_class = true;
                out.push('[');
                if chars.peek() == Some(&'^') {
                    out.push(chars.next().unwrap());
                }
            }
            ']' if in_class => {
                in_class = false;
                out.push(']');
            }
            '.' if !in_class => out.push_str(r"[^\n\r\u{2028}\u{2029}]"),
            c if ignore_case && c.is_ascii_alphabetic() => {
                let (lo, up) = (c.to_ascii_lowercase(), c.to_ascii_uppercase());
                if in_class {
                    out.push(lo);
                    out.push(up);
                } else {
                    out.push_str(&format!("[{lo}{up}]"));
                }
            }
            c => out.push(c),
        }
    }
    regex::Regex::new(&out).unwrap_or_else(|e| panic!("bad regex {pattern}: {e}"))
}

/// `str.replace(/re/g, ...)` semantics for a whitespace run: JS `\s+` → `with`.
pub fn collapse_ws(s: &str, with: &str) -> String {
    let mut out = String::new();
    let mut in_ws = false;
    for c in s.chars() {
        if is_js_whitespace(c) {
            if !in_ws {
                out.push_str(with);
            }
            in_ws = true;
        } else {
            out.push(c);
            in_ws = false;
        }
    }
    out
}

/// `s.charAt(0).toUpperCase() + s.slice(1)`. A character outside the BMP is left alone,
/// since `charAt(0)` only sees half of it.
pub fn capitalize_first(s: &str) -> String {
    let mut it = s.chars();
    match it.next() {
        Some(c) if c.len_utf16() == 1 => c.to_uppercase().chain(it).collect(),
        _ => s.to_string(),
    }
}

/// Node's `path.win32.basename(p)`.
pub fn win32_basename(p: &str) -> &str {
    let b = p.as_bytes();
    let start = if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' { 2 } else { 0 };
    let rest = p[start..].trim_end_matches(['/', '\\']);
    match rest.rfind(['/', '\\']) {
        Some(i) => &rest[i + 1..],
        None => rest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_print_like_js() {
        for (x, s) in [
            (1.0, "1"),
            (34.0, "34"),
            (0.1, "0.1"),
            (1.5e-7, "1.5e-7"),
            (1e21, "1e+21"),
            (123456789012.0, "123456789012"),
            (0.000001, "0.000001"),
            (-2.5, "-2.5"),
        ] {
            assert_eq!(number_to_string(x), s);
        }
    }

    #[test]
    fn number_coercion_like_js() {
        assert_eq!(to_number(Some(&json!(null))), 0.0);
        assert!(to_number(None).is_nan());
        assert_eq!(to_number(Some(&json!(" 12 "))), 12.0);
        assert_eq!(to_number(Some(&json!(""))), 0.0);
        assert_eq!(to_number(Some(&json!("0x10"))), 16.0);
        assert_eq!(to_number(Some(&json!([5]))), 5.0);
        assert_eq!(to_number(Some(&json!([]))), 0.0);
        assert!(to_number(Some(&json!("1_0"))).is_nan());
        assert!(to_number(Some(&json!("inf"))).is_nan());
        assert!(to_number(Some(&json!({}))).is_nan());
    }

    #[test]
    fn basename_like_node_win32() {
        assert_eq!(win32_basename("C:\\a\\b.zip"), "b.zip");
        assert_eq!(win32_basename("file/x.zip"), "x.zip");
        assert_eq!(win32_basename("a/b/"), "b");
        assert_eq!(win32_basename("C:x.zip"), "x.zip");
        assert_eq!(win32_basename(""), "");
    }
}
