//! The message V8's `JSON.parse` (and so `fetch`'s `res.json()`) throws for text that isn't
//! JSON, found by scanning the way V8's JsonParser does: the same error kinds at the same
//! positions (in UTF-16 units).

struct Scan {
    s: Vec<u16>,
    i: usize,
}

enum Fail {
    /// Ran out of text where a value was expected.
    End,
    /// `Unexpected token 'c', "…" is not valid JSON` at this position.
    Token(usize),
    /// `<message> in JSON at position N (line L column C)`.
    At(&'static str, usize),
}

impl Scan {
    fn peek(&self) -> Option<u16> {
        self.s.get(self.i).copied()
    }

    fn ws(&mut self) {
        while matches!(self.peek(), Some(0x20 | 0x09 | 0x0a | 0x0d)) {
            self.i += 1;
        }
    }

    fn value(&mut self) -> Result<(), Fail> {
        self.ws();
        let Some(c) = self.peek() else { return Err(Fail::End) };
        match c {
            0x22 => self.string(),
            0x7b => self.object(),
            0x5b => self.array(),
            0x2d | 0x30..=0x39 => self.number(),
            0x74 => self.literal("true"),
            0x66 => self.literal("false"),
            0x6e => self.literal("null"),
            _ => Err(Fail::Token(self.i)),
        }
    }

    fn literal(&mut self, word: &str) -> Result<(), Fail> {
        for w in word.encode_utf16() {
            match self.peek() {
                None => return Err(Fail::End),
                Some(c) if c == w => self.i += 1,
                Some(_) => return Err(Fail::Token(self.i)),
            }
        }
        Ok(())
    }

    fn digits(&mut self) -> usize {
        let start = self.i;
        while matches!(self.peek(), Some(0x30..=0x39)) {
            self.i += 1;
        }
        self.i - start
    }

    fn number(&mut self) -> Result<(), Fail> {
        if self.peek() == Some(0x2d) {
            self.i += 1;
            if !matches!(self.peek(), Some(0x30..=0x39)) {
                return Err(Fail::At("No number after minus sign", self.i));
            }
        }
        if self.peek() == Some(0x30) {
            self.i += 1;
            if matches!(self.peek(), Some(0x30..=0x39)) {
                return Err(Fail::At("Unexpected number", self.i));
            }
        } else {
            self.digits();
        }
        if self.peek() == Some(0x2e) {
            self.i += 1;
            if self.digits() == 0 {
                return Err(Fail::At("Unterminated fractional number", self.i));
            }
        }
        if matches!(self.peek(), Some(0x65 | 0x45)) {
            self.i += 1;
            if matches!(self.peek(), Some(0x2b | 0x2d)) {
                self.i += 1;
            }
            if self.digits() == 0 {
                return Err(Fail::At("Exponent part is missing a number", self.i));
            }
        }
        Ok(())
    }

    fn string(&mut self) -> Result<(), Fail> {
        self.i += 1;
        loop {
            let Some(c) = self.peek() else { return Err(Fail::At("Unterminated string", self.i)) };
            match c {
                0x22 => {
                    self.i += 1;
                    return Ok(());
                }
                0x5c => {
                    self.i += 1;
                    match self.peek() {
                        Some(0x22 | 0x5c | 0x2f | 0x62 | 0x66 | 0x6e | 0x72 | 0x74) => self.i += 1,
                        Some(0x75) => {
                            self.i += 1;
                            for _ in 0..4 {
                                if !self.peek().is_some_and(|h| (h as u8 as u16 == h) && (h as u8).is_ascii_hexdigit()) {
                                    return Err(Fail::At("Bad Unicode escape", self.i));
                                }
                                self.i += 1;
                            }
                        }
                        None => return Err(Fail::At("Unterminated string", self.i)),
                        Some(_) => return Err(Fail::At("Bad escaped character", self.i)),
                    }
                }
                c if c < 0x20 => return Err(Fail::At("Bad control character in string literal", self.i)),
                _ => self.i += 1,
            }
        }
    }

    fn object(&mut self) -> Result<(), Fail> {
        self.i += 1;
        self.ws();
        if self.peek() == Some(0x7d) {
            self.i += 1;
            return Ok(());
        }
        let mut first = true;
        loop {
            if self.peek() != Some(0x22) {
                return Err(Fail::At(if first { "Expected property name or '}'" } else { "Expected double-quoted property name" }, self.i));
            }
            first = false;
            self.string()?;
            self.ws();
            if self.peek() != Some(0x3a) {
                return Err(Fail::At("Expected ':' after property name", self.i));
            }
            self.i += 1;
            self.value()?;
            self.ws();
            match self.peek() {
                Some(0x2c) => {
                    self.i += 1;
                    self.ws();
                }
                Some(0x7d) => {
                    self.i += 1;
                    return Ok(());
                }
                _ => return Err(Fail::At("Expected ',' or '}' after property value", self.i)),
            }
        }
    }

    fn array(&mut self) -> Result<(), Fail> {
        self.i += 1;
        self.ws();
        if self.peek() == Some(0x5d) {
            self.i += 1;
            return Ok(());
        }
        loop {
            self.value()?;
            self.ws();
            match self.peek() {
                Some(0x2c) => self.i += 1,
                Some(0x5d) => {
                    self.i += 1;
                    return Ok(());
                }
                _ => return Err(Fail::At("Expected ',' or ']' after array element", self.i)),
            }
        }
    }
}

/// V8's message for `JSON.parse(text)`, or None when V8 would accept it.
pub fn parse_error(text: &str) -> Option<String> {
    let mut p = Scan { s: text.encode_utf16().collect(), i: 0 };
    let r = p.value().and_then(|()| {
        p.ws();
        if p.i < p.s.len() { Err(Fail::At("Unexpected non-whitespace character after JSON", p.i)) } else { Ok(()) }
    });
    let s = &p.s;
    let utf16 = |a: usize, b: usize| String::from_utf16_lossy(&s[a..b]);
    match r {
        Ok(()) => None,
        Err(Fail::End) => Some("Unexpected end of JSON input".into()),
        Err(Fail::Token(i)) => {
            let n = s.len();
            let ctx = if n <= 20 {
                format!("\"{}\"", utf16(0, n))
            } else {
                let (a, b) = (i.saturating_sub(10), (i + 10).min(n));
                format!("{}\"{}\"{}", if a > 0 { "..." } else { "" }, utf16(a, b), if b < n { "..." } else { "" })
            };
            Some(format!("Unexpected token '{}', {ctx} is not valid JSON", utf16(i, i + 1)))
        }
        Err(Fail::At(msg, i)) => {
            let before = &s[..i];
            let line = before.iter().filter(|&&c| c == 0x0a).count() + 1;
            let col = i - before.iter().rposition(|&c| c == 0x0a).map_or(0, |p| p + 1) + 1;
            let at = if msg.ends_with("after JSON") { "" } else { " in JSON" };
            Some(format!("{msg}{at} at position {i} (line {line} column {col})"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_v8() {
        for (t, want) in [
            ("not json", "Unexpected token 'o', \"not json\" is not valid JSON"),
            ("[1,]", "Unexpected token ']', \"[1,]\" is not valid JSON"),
            ("{\"a\":1} z", "Unexpected non-whitespace character after JSON at position 8 (line 1 column 9)"),
            ("{\"a\":", "Unexpected end of JSON input"),
            ("{bad", "Expected property name or '}' in JSON at position 1 (line 1 column 2)"),
            ("<html><head><title>502 Bad Gateway</title></head></html>", "Unexpected token '<', \"<html><hea\"... is not valid JSON"),
            ("this is a fairly long piece of text that is not json at all", "Unexpected token 'h', \"this is a f\"... is not valid JSON"),
            ("{\"a\": tru }", "Unexpected token ' ', \"{\"a\": tru }\" is not valid JSON"),
            ("\"abc", "Unterminated string in JSON at position 4 (line 1 column 5)"),
            ("{\"a\":1,}", "Expected double-quoted property name in JSON at position 7 (line 1 column 8)"),
            ("[1 2]", "Expected ',' or ']' after array element in JSON at position 3 (line 1 column 4)"),
            ("{\"a\" 1}", "Expected ':' after property name in JSON at position 5 (line 1 column 6)"),
            ("01", "Unexpected number in JSON at position 1 (line 1 column 2)"),
            ("-", "No number after minus sign in JSON at position 1 (line 1 column 2)"),
            ("1e", "Exponent part is missing a number in JSON at position 2 (line 1 column 3)"),
            ("{\"a\":1", "Expected ',' or '}' after property value in JSON at position 6 (line 1 column 7)"),
            ("[", "Unexpected end of JSON input"),
            ("  ", "Unexpected end of JSON input"),
            ("{\"a\":\"b\nc\"}", "Bad control character in string literal in JSON at position 7 (line 1 column 8)"),
            ("<aaaaaaaaaaaaaaaaaaa", "Unexpected token '<', \"<aaaaaaaaaaaaaaaaaaa\" is not valid JSON"),
            ("<aaaaaaaaaaaaaaaaaaaa", "Unexpected token '<', \"<aaaaaaaaa\"... is not valid JSON"),
        ] {
            assert_eq!(parse_error(t).as_deref(), Some(want), "{t:?}");
        }
        assert_eq!(parse_error(" {\"a\":[1,2.5e-3,true,null,\"\\u00e9\"]} "), None);
    }
}
