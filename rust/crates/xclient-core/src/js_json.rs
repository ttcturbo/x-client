//! Reading JSON the way `JSON.parse` does, for code that only looks at a few top-level fields
//! of text from the network.
//!
//! Where serde_json would answer differently:
//! - a lone surrogate escape (`"\ud800"`) is valid for `JSON.parse`; here it decodes to U+FFFD,
//!   which no ASCII check can tell apart from the JS string;
//! - there is no nesting limit: values are skipped without recursion, so a deep array neither
//!   fails (serde stops at 128) nor overflows the stack.
//!
//! Duplicate keys: the last one wins, as in JS.

/// A whole document: its top-level object's members as raw value slices, or what else it was.
pub enum Top<'a> {
    Object(Vec<(String, &'a str)>),
    Null,
    Other,
}

impl<'a> Top<'a> {
    /// `obj[key]` as a raw JSON slice (`None` = undefined; non-objects have no members here).
    pub fn get(&self, key: &str) -> Option<&'a str> {
        match self {
            Top::Object(members) => members.iter().rev().find(|(k, _)| k == key).map(|(_, v)| *v),
            _ => None,
        }
    }
}

/// `JSON.parse(text)`, keeping only the top level. `None` where `JSON.parse` throws.
pub fn parse_top(text: &str) -> Option<Top<'_>> {
    let mut s = Scanner { b: text.as_bytes(), i: 0 };
    s.ws();
    let top = match s.peek() {
        Some(b'{') => {
            s.i += 1;
            let mut members = Vec::new();
            s.ws();
            if s.peek() == Some(b'}') {
                s.i += 1;
            } else {
                loop {
                    s.ws();
                    let key = s.string()?;
                    s.ws();
                    s.expect(b':')?;
                    s.ws();
                    let start = s.i;
                    s.skip_value()?;
                    members.push((key, &text[start..s.i]));
                    s.ws();
                    match s.next()? {
                        b',' => continue,
                        b'}' => break,
                        _ => return None,
                    }
                }
            }
            Top::Object(members)
        }
        Some(b'n') => {
            s.skip_value()?;
            Top::Null
        }
        _ => {
            s.skip_value()?;
            Top::Other
        }
    };
    s.ws();
    (s.i == s.b.len()).then_some(top)
}

/// Truthiness of a raw JSON value.
pub fn truthy(raw: &str) -> bool {
    match raw.as_bytes().first() {
        Some(b'"') => raw != "\"\"",
        Some(b't' | b'{' | b'[') => true,
        Some(b'f' | b'n') | None => false,
        Some(_) => number(raw).is_some_and(|x| x != 0.0 && !x.is_nan()),
    }
}

/// The value if it is a number.
pub fn number(raw: &str) -> Option<f64> {
    matches!(raw.as_bytes().first(), Some(b'-' | b'0'..=b'9')).then(|| raw.parse().ok()).flatten()
}

/// The value if it is a string.
pub fn string(raw: &str) -> Option<String> {
    if !raw.starts_with('"') {
        return None;
    }
    Scanner { b: raw.as_bytes(), i: 0 }.string()
}

/// `String(value)`: arrays join their items (`null` items as ""), objects are "[object Object]".
/// `None` for arrays nested deeper than `Array.prototype.join` gets in V8 before it runs out
/// of stack (a RangeError there) — roughly; the exact depth depends on V8's stack.
pub fn to_js_string(raw: &str) -> Option<String> {
    Scanner { b: raw.as_bytes(), i: 0 }.value_string()
}

/// Node 24 manages 3119 levels on the main thread; Electron's stack may differ.
const MAX_JOIN_DEPTH: usize = 3119;

struct Scanner<'a> {
    b: &'a [u8],
    i: usize,
}

impl Scanner<'_> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    fn next(&mut self) -> Option<u8> {
        let c = self.peek()?;
        self.i += 1;
        Some(c)
    }

    fn expect(&mut self, c: u8) -> Option<()> {
        (self.next()? == c).then_some(())
    }

    /// JSON whitespace is only these four (no BOM, no NBSP).
    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.i += 1;
        }
    }

    fn string(&mut self) -> Option<String> {
        self.expect(b'"')?;
        let mut units: Vec<u16> = Vec::new();
        loop {
            let start = self.i;
            while let Some(c) = self.peek() {
                if c == b'"' || c == b'\\' || c < 0x20 {
                    break;
                }
                self.i += 1;
            }
            // The input is a &str and the run stops at ASCII bytes, so it is valid UTF-8.
            units.extend(std::str::from_utf8(&self.b[start..self.i]).ok()?.encode_utf16());
            match self.next()? {
                b'"' => return Some(String::from_utf16_lossy(&units)),
                b'\\' => {
                    let u = match self.next()? {
                        b'"' => b'"' as u16,
                        b'\\' => b'\\' as u16,
                        b'/' => b'/' as u16,
                        b'b' => 8,
                        b'f' => 12,
                        b'n' => 10,
                        b'r' => 13,
                        b't' => 9,
                        b'u' => {
                            let hex = self.b.get(self.i..self.i + 4)?;
                            if !hex.iter().all(u8::is_ascii_hexdigit) {
                                return None;
                            }
                            self.i += 4;
                            u16::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?
                        }
                        _ => return None,
                    };
                    units.push(u);
                }
                _ => return None, // a raw control character
            }
        }
    }

    fn number(&mut self) -> Option<()> {
        let digits = |s: &mut Self| {
            let start = s.i;
            while matches!(s.peek(), Some(b'0'..=b'9')) {
                s.i += 1;
            }
            s.i > start
        };
        if self.peek() == Some(b'-') {
            self.i += 1;
        }
        match self.peek() {
            Some(b'0') => self.i += 1,
            Some(b'1'..=b'9') => {
                digits(self);
            }
            _ => return None,
        }
        if self.peek() == Some(b'.') {
            self.i += 1;
            if !digits(self) {
                return None;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.i += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.i += 1;
            }
            if !digits(self) {
                return None;
            }
        }
        Some(())
    }

    fn literal(&mut self, word: &[u8]) -> Option<()> {
        if self.b.get(self.i..self.i + word.len())? != word {
            return None;
        }
        self.i += word.len();
        Some(())
    }

    /// One scalar, or the opening of a container (pushed on `stack`; true if it was empty).
    fn open(&mut self, stack: &mut Vec<u8>) -> Option<()> {
        match self.peek()? {
            b'{' => {
                self.i += 1;
                self.ws();
                if self.peek() == Some(b'}') {
                    self.i += 1;
                } else {
                    stack.push(b'{');
                    self.string()?;
                    self.ws();
                    self.expect(b':')?;
                }
            }
            b'[' => {
                self.i += 1;
                self.ws();
                if self.peek() == Some(b']') {
                    self.i += 1;
                } else {
                    stack.push(b'[');
                }
            }
            b'"' => {
                self.string()?;
            }
            b't' => self.literal(b"true")?,
            b'f' => self.literal(b"false")?,
            b'n' => self.literal(b"null")?,
            _ => self.number()?,
        }
        Some(())
    }

    /// Skips one value of any depth without recursion.
    fn skip_value(&mut self) -> Option<()> {
        let mut stack: Vec<u8> = Vec::new();
        loop {
            self.ws();
            let depth = stack.len();
            self.open(&mut stack)?;
            if stack.len() > depth {
                continue; // a non-empty container: its first value comes next
            }
            // A value is complete: close every container that ends here.
            loop {
                let Some(&top) = stack.last() else { return Some(()) };
                self.ws();
                match self.next()? {
                    b',' => {
                        if top == b'{' {
                            self.ws();
                            self.string()?;
                            self.ws();
                            self.expect(b':')?;
                        }
                        break;
                    }
                    b'}' if top == b'{' => {
                        stack.pop();
                    }
                    b']' if top == b'[' => {
                        stack.pop();
                    }
                    _ => return None,
                }
            }
        }
    }

    /// `String(value)` of an already validated value.
    /// No recursion: the parts of each open array are kept on a stack.
    fn value_string(&mut self) -> Option<String> {
        let mut open: Vec<Vec<String>> = Vec::new();
        loop {
            self.ws();
            let start = self.i;
            let mut piece = match self.peek()? {
                b'[' => {
                    if open.len() >= MAX_JOIN_DEPTH {
                        return None;
                    }
                    self.i += 1;
                    self.ws();
                    if self.peek() == Some(b']') {
                        self.i += 1;
                        String::new()
                    } else {
                        open.push(Vec::new());
                        continue;
                    }
                }
                // A null item joins as ""; only a bare null is "null".
                b'n' if !open.is_empty() => {
                    self.literal(b"null")?;
                    String::new()
                }
                b'"' => self.string()?,
                b'{' => {
                    self.skip_value()?;
                    "[object Object]".into()
                }
                _ => {
                    self.skip_value()?;
                    let raw = std::str::from_utf8(&self.b[start..self.i]).ok()?;
                    match number(raw) {
                        Some(x) => crate::js::number_to_string(x),
                        None => raw.to_string(), // true / false / null
                    }
                }
            };
            loop {
                let Some(parts) = open.last_mut() else { return Some(piece) };
                parts.push(piece);
                self.ws();
                match self.next()? {
                    b',' => break,
                    b']' => piece = open.pop()?.join(","),
                    _ => return None,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_json_parse() {
        // Valid for JSON.parse, so valid here.
        assert!(parse_top(r#" {"a":"\ud800","a":2} "#).is_some());
        assert_eq!(parse_top(r#"{"a":1,"a":2}"#).unwrap().get("a"), Some("2"));
        let deep = format!("{}{}", "[".repeat(200_000), "]".repeat(200_000));
        assert!(matches!(parse_top(&deep), Some(Top::Other)));
        assert!(matches!(parse_top("null"), Some(Top::Null)));
        // Rejected by JSON.parse.
        for bad in ["", "{", "{}x", "\u{feff}{}", "01", "1.", "-", ".5", "+1", "[1,]", "{\"a\":1,}", "'a'", "\"\t\"", "\"\\x\"", "nul", "\u{a0}1"] {
            assert!(parse_top(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn js_string_and_truthiness() {
        assert_eq!(to_js_string(r#"[["ab"],null,[1.50,true]]"#).as_deref(), Some("ab,,1.5,true"));
        assert_eq!(to_js_string("1e21").as_deref(), Some("1e+21"));
        assert_eq!(to_js_string(r#"{"a":[]}"#).as_deref(), Some("[object Object]"));
        assert_eq!(to_js_string(r#""\ud83d\ude00x""#).as_deref(), Some("😀x"));
        assert!(!truthy("-0") && !truthy("0e5") && !truthy("\"\"") && truthy("\"\\u0000\"") && truthy("[]"));
        let nest = |n: usize| format!("{}\"x\"{}", "[".repeat(n), "]".repeat(n));
        assert_eq!(to_js_string(&nest(3119)).as_deref(), Some("x"));
        assert_eq!(to_js_string(&nest(3120)), None);
        assert_eq!(to_js_string("null").as_deref(), Some("null"));
        assert_eq!(to_js_string("[null, 1 ,\"a\"]").as_deref(), Some(",1,a"));
        assert_eq!(number("1.0e0"), Some(1.0));
        assert_eq!(number("\"1\""), None);
    }
}
