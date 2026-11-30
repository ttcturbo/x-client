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
                    // JS `\b` is an ASCII word boundary; Rust's default one is Unicode.
                    ('b', false) => out.push_str(r"(?-u:\b)"),
                    // JS `\w` (without the u flag) is ASCII only, even with `i`.
                    ('w', false) => out.push_str("[A-Za-z0-9_]"),
                    // JS `D` is anything but an ASCII digit.
                    ('D', false) => out.push_str("[^0-9]"),
                    ('w', true) => out.push_str("A-Za-z0-9_"),
                    ('W', false) => out.push_str("[^A-Za-z0-9_]"),
                    ('D' | 'S' | 'W' | 'b' | 'B', _) => panic!("\\{e} not supported by js::regex"),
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
            // A letter range in a class (`[a-f]`) folds as two ranges, never `[aA-fF]`.
            c if ignore_case && in_class && c.is_ascii_alphabetic() && chars.peek() == Some(&'-') => {
                let mut ahead = chars.clone();
                ahead.next();
                match ahead.next() {
                    Some(end) if end.is_ascii_alphabetic() => {
                        chars.next();
                        chars.next();
                        let (a, b) = (c.to_ascii_lowercase(), end.to_ascii_lowercase());
                        let (au, bu) = (c.to_ascii_uppercase(), end.to_ascii_uppercase());
                        out.push_str(&format!("{a}-{b}{au}-{bu}"));
                    }
                    _ => {
                        out.push(c.to_ascii_lowercase());
                        out.push(c.to_ascii_uppercase());
                    }
                }
            }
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

/// `Math.round(x)`: halves round up (toward +Infinity), unlike Rust's `round`.
pub fn round(x: f64) -> f64 {
    let f = x.floor();
    if x - f >= 0.5 { f + 1.0 } else { f }
}

/// `Math.max(a, b)` / `Math.min(a, b)`: NaN wins.
pub fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}
pub fn min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}

/// Node's `path.win32.join(base, rel)`: `/` becomes `\`, repeated separators collapse, and
/// `.` / `..` segments resolve.
pub fn path_join(base: &str, rel: &str) -> String {
    if rel.is_empty() {
        return normalize_path(base);
    }
    normalize_path(&format!("{base}\\{rel}"))
}

/// Node's `path.win32.normalize` (drive-letter or relative paths).
pub fn normalize_path(p: &str) -> String {
    let p = p.replace('/', "\\");
    let (prefix, rest) = match p.as_bytes() {
        [d, b':', b'\\', ..] if d.is_ascii_alphabetic() => (p[..3].to_string(), &p[3..]),
        _ => (String::new(), p.as_str()),
    };
    let mut parts: Vec<&str> = Vec::new();
    for seg in rest.split('\\') {
        match seg {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|l| *l != "..") {
                    parts.pop();
                } else if prefix.is_empty() {
                    parts.push("..");
                }
            }
            s => parts.push(s),
        }
    }
    let mut out = prefix + &parts.join("\\");
    if rest.ends_with('\\') && !parts.is_empty() {
        out.push('\\');
    }
    out
}

/// Node's `path.win32.resolve(p)`: relative paths resolve against the working directory, and
/// the result has no trailing separator (except a drive root).
pub fn resolve(p: &str) -> String {
    let p = p.replace('/', "\\");
    let b = p.as_bytes();
    let absolute = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\';
    let full = if absolute {
        p
    } else {
        let cwd = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
        if p.is_empty() { cwd } else { format!("{cwd}\\{p}") }
    };
    let mut out = normalize_path(&full);
    if out.len() > 3 && out.ends_with('\\') {
        out.pop();
    }
    out
}

/// `path.dirname(p)` for a normalized absolute Windows path.
pub fn dirname(p: &str) -> String {
    let trimmed = p.trim_end_matches('\\');
    match trimmed.rfind('\\') {
        Some(2) if trimmed.as_bytes().get(1) == Some(&b':') => trimmed[..3].to_string(),
        Some(i) => trimmed[..i].to_string(),
        None => ".".into(),
    }
}

/// The `message` of a Node fs error, e.g. `EPERM: operation not permitted, unlink 'C:\x'`,
/// from the Windows error that libuv would have mapped.
pub fn fs_error_message(err: &std::io::Error, syscall: &str, path: &str) -> String {
    let (code, text) = match err.raw_os_error() {
        Some(2 | 3) => ("ENOENT", "no such file or directory"),
        Some(5) => ("EPERM", "operation not permitted"),
        Some(32 | 33) => ("EBUSY", "resource busy or locked"),
        Some(80 | 183) => ("EEXIST", "file already exists"),
        Some(145) => ("ENOTEMPTY", "directory not empty"),
        Some(267) => ("ENOTDIR", "not a directory"),
        _ => match err.kind() {
            std::io::ErrorKind::NotFound => ("ENOENT", "no such file or directory"),
            std::io::ErrorKind::PermissionDenied => ("EPERM", "operation not permitted"),
            _ => ("UNKNOWN", "unknown error"),
        },
    };
    format!("{code}: {text}, {syscall} '{path}'")
}

/// `a.localeCompare(b)` in Node's default (en-US) locale: ICU root collation, where `_` and
/// `-` sort before digits, digits before letters, and `a` before `A` before `b`.
pub fn locale_compare(a: &str, b: &str) -> std::cmp::Ordering {
    use std::sync::OnceLock;
    static COLLATOR: OnceLock<icu_collator::CollatorBorrowed<'static>> = OnceLock::new();
    COLLATOR
        .get_or_init(|| icu_collator::Collator::try_new(Default::default(), Default::default()).expect("root collator"))
        .compare(a, b)
}

/// `a.localeCompare(b, undefined, { numeric: true, sensitivity: 'base' })`: digit runs compare
/// as numbers (jdk-25.0.10 after jdk-25.0.9) and case/accents are ignored.
pub fn locale_compare_numeric_base(a: &str, b: &str) -> std::cmp::Ordering {
    use icu_collator::options::{CollatorOptions, Strength};
    use icu_collator::CollatorPreferences;
    use icu_collator::preferences::CollationNumericOrdering;
    use std::sync::OnceLock;
    static COLLATOR: OnceLock<icu_collator::CollatorBorrowed<'static>> = OnceLock::new();
    COLLATOR
        .get_or_init(|| {
            let mut prefs = CollatorPreferences::default();
            prefs.numeric_ordering = Some(CollationNumericOrdering::True);
            let mut opts = CollatorOptions::default();
            opts.strength = Some(Strength::Primary);
            icu_collator::Collator::try_new(prefs, opts).expect("numeric collator")
        })
        .compare(a, b)
}

/// `a.localeCompare(b, undefined, { sensitivity: 'base' })`: case and accents ignored.
pub fn locale_compare_base(a: &str, b: &str) -> std::cmp::Ordering {
    use icu_collator::options::{CollatorOptions, Strength};
    use std::sync::OnceLock;
    static COLLATOR: OnceLock<icu_collator::CollatorBorrowed<'static>> = OnceLock::new();
    COLLATOR
        .get_or_init(|| {
            let mut opts = CollatorOptions::default();
            opts.strength = Some(Strength::Primary);
            icu_collator::Collator::try_new(Default::default(), opts).expect("base collator")
        })
        .compare(a, b)
}

/// `fs.renameSync(src, dest)` as Node does it on Windows (MoveFileEx with replace): a file
/// replaces a file, but an existing folder is never replaced and a folder never replaces a
/// file. Rust's `fs::rename` replaces an empty folder, which Node can't.
pub fn node_rename(src: impl AsRef<std::path::Path>, dest: impl AsRef<std::path::Path>) -> std::io::Result<()> {
    let (src, dest) = (src.as_ref(), dest.as_ref());
    if let Ok(d) = std::fs::symlink_metadata(dest) {
        let src_is_dir = std::fs::symlink_metadata(src).is_ok_and(|m| m.is_dir());
        // Renaming a path onto itself (or a different case of it) is fine.
        let same = src.to_string_lossy().to_lowercase() == dest.to_string_lossy().to_lowercase();
        if !same && (d.is_dir() || src_is_dir) {
            return Err(std::io::Error::from_raw_os_error(5)); // EPERM, as libuv maps it
        }
    }
    std::fs::rename(src, dest)
}

/// `parseInt(s, 10)`: leading whitespace, a sign, then the leading digits; NaN without digits.
pub fn parse_int(s: &str) -> f64 {
    let t = s.trim_start_matches(is_js_whitespace);
    let (neg, rest) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let digits: &str = &rest[..rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len())];
    if digits.is_empty() {
        return f64::NAN;
    }
    let n: f64 = digits.parse().unwrap_or(f64::NAN);
    if neg { -n } else { n }
}

/// `arr.sort(cmp)` as V8 runs it on an array shorter than 64: one run is found (a descending
/// one reversed), then the rest goes in by binary insertion. Done step for step, a comparator
/// that isn't consistent (`a.includes(x) ? -1 : b.includes(x) ? 1 : 0`) leaves the same order
/// as Node. Longer arrays use a stable sort, which is what V8 gives for consistent comparators.
pub fn v8_sort<T>(v: &mut [T], mut cmp: impl FnMut(&T, &T) -> f64) {
    let n = v.len();
    if n < 2 {
        return;
    }
    if n >= 64 {
        v.sort_by(|a, b| cmp(a, b).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        return;
    }
    let descending = cmp(&v[1], &v[0]) < 0.0;
    let mut run = 2;
    while run < n {
        let order = cmp(&v[run], &v[run - 1]);
        if (descending && order >= 0.0) || (!descending && order < 0.0) {
            break;
        }
        run += 1;
    }
    if descending {
        v[..run].reverse();
    }
    for start in run..n {
        let (mut left, mut right) = (0, start);
        while left < right {
            let mid = left + ((right - left) >> 1);
            if cmp(&v[start], &v[mid]) < 0.0 {
                right = mid;
            } else {
                left = mid + 1;
            }
        }
        v[left..=start].rotate_right(1);
    }
}

/// `{ ...v }`: an object's own fields, an array's or string's indexes; nothing for other values.
pub fn spread(v: Option<&Value>) -> serde_json::Map<String, Value> {
    match v {
        Some(Value::Object(m)) => m.clone(),
        Some(Value::Array(items)) => items.iter().enumerate().map(|(i, x)| (i.to_string(), x.clone())).collect(),
        Some(Value::String(s)) => s.chars().enumerate().map(|(i, c)| (i.to_string(), Value::String(c.to_string()))).collect(),
        _ => serde_json::Map::new(),
    }
}

/// Node's `path.win32.extname(p)`: from the last `.` of the last segment, but `''` for a
/// name that starts with its only dot (`.mp3`) and for `..`.
pub fn extname(p: &str) -> &str {
    let base = win32_basename(p);
    match base.rfind('.') {
        None | Some(0) => "",
        Some(_) if base == ".." => "",
        Some(i) => &base[i..],
    }
}

/// `a < b` on JS strings: UTF-16 code unit order.
pub fn utf16_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `fs.statSync(p).mtimeMs`.
pub fn mtime_ms(meta: &std::fs::Metadata) -> f64 {
    match meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()) {
        Some(d) => d.as_secs() as f64 * 1e3 + f64::from(d.subsec_nanos()) / 1e6,
        None => 0.0,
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
    fn v8_sort_matches_node_for_an_inconsistent_comparator() {
        // Expected orders printed by Node 24 for `a.includes('26.2') ? -1 : b.includes('26.2') ? 1 : 0`.
        let cmp = |a: &&str, b: &&str| if a.contains("26.2") { -1.0 } else if b.contains("26.2") { 1.0 } else { 0.0 };
        for (input, want) in [
            (vec!["a", "x26.2", "b", "y26.2", "c"], vec!["y26.2", "x26.2", "a", "b", "c"]),
            (vec!["p26.2", "q26.2", "r26.2"], vec!["r26.2", "q26.2", "p26.2"]),
            (vec!["z", "y", "x26.2"], vec!["x26.2", "z", "y"]),
            (vec!["1.21.JSON", "26.2.json", "fabric-26.2.json", "arr.json"], vec!["fabric-26.2.json", "26.2.json", "1.21.JSON", "arr.json"]),
        ] {
            let mut v = input.clone();
            v8_sort(&mut v, cmp);
            assert_eq!(v, want, "sorting {input:?}");
        }
    }

    #[test]
    fn extname_matches_node() {
        let cases = [
            ("a.mp3", ".mp3"), (".mp3", ""), ("..", ""), ("...", "."), ("..c", ".c"), ("a.", "."),
            (r"C:\x\song.WAV", ".WAV"), (r"dir\.hidden", ""), ("x.tar.gz", ".gz"), ("noext", ""),
        ];
        for (p, want) in cases {
            assert_eq!(extname(p), want, "extname({p:?})");
        }
    }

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

    #[test]
    fn math_round_like_js() {
        assert_eq!(round(2.5), 3.0);
        assert_eq!(round(-2.5), -2.0);
        assert_eq!(round(0.49999999999999994), 0.0);
        assert_eq!(round(-0.6), -1.0);
    }

    #[test]
    fn path_join_like_node_win32() {
        assert_eq!(path_join("C:\\a\\b", "c/d.png"), "C:\\a\\b\\c\\d.png");
        assert_eq!(path_join("C:\\a\\b\\electron", "..\\.."), "C:\\a");
        assert_eq!(path_join("C:\\a", "..\\..\\x"), "C:\\x");
        assert_eq!(path_join("C:\\a\\\\b\\", ".\\c"), "C:\\a\\b\\c");
        assert_eq!(dirname("C:\\a\\b.jar"), "C:\\a");
        assert_eq!(dirname("C:\\b.jar"), "C:\\");
    }

    #[test]
    fn locale_compare_like_node_en_us() {
        // Node: ['b','a','A','_a','-a','a b','ab','a-b','a_b','a.b','a+b','a1','10','9','B'].sort(localeCompare)
        let mut v = ["b", "a", "A", "_a", "-a", "a b", "ab", "a-b", "a_b", "a.b", "a+b", "a1", "10", "9", "B"];
        v.sort_by(|a, b| locale_compare(a, b));
        assert_eq!(v, ["_a", "-a", "10", "9", "a", "A", "a b", "a_b", "a-b", "a.b", "a+b", "a1", "ab", "b", "B"]);
    }

    #[test]
    fn word_class_is_ascii() {
        // Node: 'ü x-y.z'.replace(/[^\w.-]+/g, '_') === '_x-y.z'; /\w/.test('é') === false
        assert_eq!(regex(r"[^\w.-]+", false).replace_all("ü x-y.z", "_"), "_x-y.z");
        assert!(!regex(r"\w", true).is_match("é"));
        assert!(regex(r"^\w+$", false).is_match("A_9"));
    }

    #[test]
    fn parse_int_like_node() {
        let cases = [("1", 1.0), ("12a", 12.0), ("  7", 7.0), (" -3", -3.0), ("+4", 4.0), ("0x1F", 0.0), ("1e3", 1.0), ("3.9", 3.0), ("\u{a0}5", 5.0), ("99999999999999999999", 1e20), ("\t\n8", 8.0)];
        for (s, want) in cases {
            assert_eq!(parse_int(s), want, "{s:?}");
        }
        assert!(parse_int("").is_nan() && parse_int("a").is_nan());
    }

    #[test]
    fn base_collation_like_node() {
        // Node: v.sort((a, b) => a.localeCompare(b, undefined, { sensitivity: 'base' }))
        let mut v = ["Beta.zip", "alpha.zip", "Alpha.zip", "b.zip", "10.zip", "9.zip", "é.zip", "e.zip", "_x.zip", "Z.zip"];
        v.sort_by(|a, b| locale_compare_base(a, b));
        assert_eq!(v, ["_x.zip", "10.zip", "9.zip", "alpha.zip", "Alpha.zip", "b.zip", "Beta.zip", "é.zip", "e.zip", "Z.zip"]);
    }

    #[test]
    fn numeric_base_collation_like_node() {
        // Node: v.sort((a, b) => b.localeCompare(a, undefined, { numeric: true, sensitivity: 'base' }))
        let mut v = ["jdk-25", "jdk-25.0.10", "jdk-25.0.9", "JDK-25.0.2+7", "jdk-25.0.1-hotspot", "jdk-25a", "jdk-25.0.10b", "Jdk-25.0.10"];
        v.sort_by(|a, b| locale_compare_numeric_base(b, a));
        assert_eq!(v, ["jdk-25a", "jdk-25.0.10b", "jdk-25.0.10", "Jdk-25.0.10", "jdk-25.0.9", "JDK-25.0.2+7", "jdk-25.0.1-hotspot", "jdk-25"]);
    }

    #[test]
    fn regex_word_boundary_is_ascii() {
        let r = regex(r"\b26\.(\d+)\b", false);
        assert!(r.is_match("x 26.2"));
        assert!(!r.is_match("a26.2"));
        assert!(r.is_match("é26.2"), "é is not an ASCII word character, so \\b matches before 26");
        assert!(regex("[a-f]", true).is_match("E"));
        assert!(!regex("[a-f]", true).is_match("_"));
    }
}

/// `Date.parse(s)` for the ISO forms V8 reads (`YYYY`, `YYYY-MM`, `YYYY-MM-DD`, optionally
/// `THH:mm`, `:ss`, `.fraction`, `Z` or `±HH:mm`; `t`, `z` and a space also work). Dates alone are
/// UTC, date-times without a zone local time. Anything else is NaN here, though V8's legacy
/// parser reads some more ("Nov 30 2026"): see PORT.md.
pub fn date_parse(s: &str) -> f64 {
    date_parse_iso(s.as_bytes()).unwrap_or(f64::NAN)
}

fn date_parse_iso(b: &[u8]) -> Option<f64> {
    let mut i = 0;
    let digits = |i: &mut usize, n: usize| -> Option<i64> {
        let part = b.get(*i..*i + n)?;
        if !part.iter().all(u8::is_ascii_digit) {
            return None;
        }
        *i += n;
        Some(part.iter().fold(0i64, |acc, d| acc * 10 + i64::from(d - b'0')))
    };
    let year = match b.first()? {
        b'+' | b'-' => {
            let neg = b[0] == b'-';
            i = 1;
            let y = digits(&mut i, 6)?;
            if neg && y == 0 {
                return None;
            }
            if neg { -y } else { y }
        }
        _ => digits(&mut i, 4)?,
    };
    let (mut month, mut day) = (1, 1);
    if b.get(i) == Some(&b'-') {
        i += 1;
        month = digits(&mut i, 2)?;
        if b.get(i) == Some(&b'-') {
            i += 1;
            day = digits(&mut i, 2)?;
        }
    }
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let (mut hour, mut minute, mut second, mut ms) = (0, 0, 0, 0);
    let mut offset_min: Option<i64> = Some(0);
    if i < b.len() {
        if !matches!(b[i], b'T' | b't' | b' ') {
            return None;
        }
        i += 1;
        hour = digits(&mut i, 2)?;
        if b.get(i) != Some(&b':') {
            return None;
        }
        i += 1;
        minute = digits(&mut i, 2)?;
        if b.get(i) == Some(&b':') {
            i += 1;
            second = digits(&mut i, 2)?;
            if b.get(i) == Some(&b'.') {
                i += 1;
                let start = i;
                while b.get(i).is_some_and(u8::is_ascii_digit) {
                    i += 1;
                }
                if i == start {
                    return None;
                }
                let frac = &b[start..i.min(start + 3)];
                ms = frac.iter().fold(0i64, |acc, d| acc * 10 + i64::from(d - b'0')) * 10i64.pow(3 - frac.len() as u32);
            }
        }
        offset_min = match b.get(i) {
            None => None,
            Some(b'Z' | b'z') => {
                i += 1;
                Some(0)
            }
            Some(&sign @ (b'+' | b'-')) => {
                i += 1;
                let h = digits(&mut i, 2)?;
                if b.get(i) != Some(&b':') {
                    return None;
                }
                i += 1;
                let m = digits(&mut i, 2)?;
                if h > 23 || m > 59 {
                    return None;
                }
                Some(if sign == b'-' { -(h * 60 + m) } else { h * 60 + m })
            }
            _ => return None,
        };
        if i != b.len() {
            return None;
        }
        let midnight = hour == 24 && minute == 0 && second == 0 && ms == 0;
        if !(hour < 24 || midnight) || minute > 59 || second > 59 {
            return None;
        }
    }
    // Days from 1970-01-01 to the 1st of the month, then the day (overflow rolls over, as V8's
    // MakeDay does: 2026-02-30 is March 2nd).
    let (y, m) = if month <= 2 { (year - 1, month + 9) } else { (year, month - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468 + day - 1;
    let local = ((days * 24 + hour) * 60 + minute) * 60_000 + second * 1000 + ms;
    let utc = match offset_min {
        Some(off) => local - off * 60_000,
        None => {
            use chrono::TimeZone;
            let naive = chrono::DateTime::from_timestamp_millis(local)?.naive_utc();
            chrono::Local.from_local_datetime(&naive).earliest()?.timestamp_millis()
        }
    };
    Some(utc as f64)
}
