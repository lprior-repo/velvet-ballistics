//! Strict JSON reader. Duplicate keys, lone surrogates and non-finite numbers are refused.
//! The text is kept for numbers so that `int` can demand an integer spelling.

/// One JSON value, with objects kept in document order.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(Number),
    Str(String),
    Arr(Vec<Json>),
    /// Keys are unique, as the grammar of data requires.
    Obj(Vec<(String, Json)>),
}

/// A JSON number, kept as its source text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Number {
    pub text: String,
    pub fraction: bool,
    pub exponent: bool,
}

impl Number {
    /// The value when the spelling is an integer with no fraction or exponent.
    #[must_use]
    pub fn integer(&self) -> Option<i64> {
        if self.fraction || self.exponent {
            return None;
        }
        self.text.parse::<i64>().ok()
    }

    /// The correctly rounded binary64 value, when finite.
    #[must_use]
    pub fn float(&self) -> Option<f64> {
        let value = self.text.parse::<f64>().ok()?;
        if value.is_finite() { Some(value) } else { None }
    }
}

/// Why a text is not JSON.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    TooDeep,
    Unexpected,
    UnterminatedString,
    BadEscape,
    LoneSurrogate,
    BadNumber,
    ControlInString,
    DuplicateKey,
    Trailing,
}

/// Deepest nesting this reader accepts. A decoded value can be at most 16 deep.
const MAX_DEPTH: usize = 32;

pub fn parse(text: &str) -> Result<Json, ParseError> {
    let mut reader = Reader { bytes: text.as_bytes(), at: 0 };
    reader.space();
    if reader.at >= reader.bytes.len() {
        return Err(ParseError::Empty);
    }
    let value = reader.value(0)?;
    reader.space();
    if reader.at == reader.bytes.len() {
        Ok(value)
    } else {
        Err(ParseError::Trailing)
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at = self.at.saturating_add(1);
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.at = self.at.saturating_add(1);
        Some(byte)
    }

    fn eat(&mut self, byte: u8) -> Result<(), ParseError> {
        if self.peek() == Some(byte) {
            self.at = self.at.saturating_add(1);
            Ok(())
        } else {
            Err(ParseError::Unexpected)
        }
    }

    fn literal(&mut self, word: &[u8], value: Json) -> Result<Json, ParseError> {
        let end = self.at.saturating_add(word.len());
        let part = self.bytes.get(self.at..end).ok_or(ParseError::Unexpected)?;
        if part != word {
            return Err(ParseError::Unexpected);
        }
        self.at = end;
        Ok(value)
    }

    fn value(&mut self, depth: usize) -> Result<Json, ParseError> {
        if depth >= MAX_DEPTH {
            return Err(ParseError::TooDeep);
        }
        match self.peek().ok_or(ParseError::Unexpected)? {
            b'n' => self.literal(b"null", Json::Null),
            b't' => self.literal(b"true", Json::Bool(true)),
            b'f' => self.literal(b"false", Json::Bool(false)),
            b'"' => Ok(Json::Str(self.string()?)),
            b'[' => self.array(depth),
            b'{' => self.object(depth),
            b'-' | b'0'..=b'9' => self.number(),
            _ => Err(ParseError::Unexpected),
        }
    }

    fn array(&mut self, depth: usize) -> Result<Json, ParseError> {
        self.eat(b'[')?;
        self.space();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.at = self.at.saturating_add(1);
            return Ok(Json::Arr(items));
        }
        loop {
            self.space();
            items.push(self.value(depth.checked_add(1).ok_or(ParseError::TooDeep)?)?);
            self.space();
            match self.bump() {
                Some(b',') => continue,
                Some(b']') => return Ok(Json::Arr(items)),
                _ => return Err(ParseError::Unexpected),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Json, ParseError> {
        self.eat(b'{')?;
        self.space();
        let mut fields: Vec<(String, Json)> = Vec::new();
        if self.peek() == Some(b'}') {
            self.at = self.at.saturating_add(1);
            return Ok(Json::Obj(fields));
        }
        loop {
            self.space();
            if self.peek() != Some(b'"') {
                return Err(ParseError::Unexpected);
            }
            let key = self.string()?;
            if fields.iter().any(|(seen, _)| seen == &key) {
                return Err(ParseError::DuplicateKey);
            }
            self.space();
            self.eat(b':')?;
            self.space();
            let value = self.value(depth.checked_add(1).ok_or(ParseError::TooDeep)?)?;
            fields.push((key, value));
            self.space();
            match self.bump() {
                Some(b',') => continue,
                Some(b'}') => return Ok(Json::Obj(fields)),
                _ => return Err(ParseError::Unexpected),
            }
        }
    }

    fn number(&mut self) -> Result<Json, ParseError> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at = self.at.saturating_add(1);
        }
        match self.peek() {
            Some(b'0') => self.at = self.at.saturating_add(1),
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.at = self.at.saturating_add(1);
                }
            }
            _ => return Err(ParseError::BadNumber),
        }
        let mut fraction = false;
        let mut exponent = false;
        if self.peek() == Some(b'.') {
            fraction = true;
            self.at = self.at.saturating_add(1);
            let digits = self.at;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.at = self.at.saturating_add(1);
            }
            if self.at == digits {
                return Err(ParseError::BadNumber);
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            exponent = true;
            self.at = self.at.saturating_add(1);
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at = self.at.saturating_add(1);
            }
            let digits = self.at;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.at = self.at.saturating_add(1);
            }
            if self.at == digits {
                return Err(ParseError::BadNumber);
            }
        }
        let raw = self.bytes.get(start..self.at).ok_or(ParseError::BadNumber)?;
        let text = std::str::from_utf8(raw).map_err(|_| ParseError::BadNumber)?;
        Ok(Json::Num(Number { text: text.to_owned(), fraction, exponent }))
    }

    fn string(&mut self) -> Result<String, ParseError> {
        self.eat(b'"')?;
        let mut out = String::new();
        loop {
            let byte = self.bump().ok_or(ParseError::UnterminatedString)?;
            match byte {
                b'"' => return Ok(out),
                b'\\' => self.escape(&mut out)?,
                0x00..=0x1f => return Err(ParseError::ControlInString),
                0x20..=0x7f => out.push(char::from(byte)),
                _ => self.utf8_tail(byte, &mut out)?,
            }
        }
    }

    fn utf8_tail(&mut self, first: u8, out: &mut String) -> Result<(), ParseError> {
        let width = match first {
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => return Err(ParseError::LoneSurrogate),
        };
        let start = self.at.saturating_sub(1);
        let end = start.saturating_add(width);
        let part = self.bytes.get(start..end).ok_or(ParseError::UnterminatedString)?;
        self.at = end;
        let text = std::str::from_utf8(part).map_err(|_| ParseError::LoneSurrogate)?;
        out.push_str(text);
        Ok(())
    }

    fn escape(&mut self, out: &mut String) -> Result<(), ParseError> {
        match self.bump().ok_or(ParseError::UnterminatedString)? {
            b'"' => out.push('"'),
            b'\\' => out.push('\\'),
            b'/' => out.push('/'),
            b'b' => out.push('\u{0008}'),
            b'f' => out.push('\u{000c}'),
            b'n' => out.push('\n'),
            b'r' => out.push('\r'),
            b't' => out.push('\t'),
            b'u' => {
                let unit = self.hex4()?;
                let scalar = if (0xd800..0xdc00).contains(&unit) {
                    if self.bump() != Some(b'\\') || self.bump() != Some(b'u') {
                        return Err(ParseError::LoneSurrogate);
                    }
                    let low = self.hex4()?;
                    if !(0xdc00..0xe000).contains(&low) {
                        return Err(ParseError::LoneSurrogate);
                    }
                    0x1_0000_u32
                        .checked_add(u32::from(unit - 0xd800) * 0x400)
                        .and_then(|n| n.checked_add(u32::from(low - 0xdc00)))
                        .ok_or(ParseError::LoneSurrogate)?
                } else if (0xdc00..0xe000).contains(&unit) {
                    return Err(ParseError::LoneSurrogate);
                } else {
                    u32::from(unit)
                };
                out.push(char::from_u32(scalar).ok_or(ParseError::LoneSurrogate)?);
            }
            _ => return Err(ParseError::BadEscape),
        }
        Ok(())
    }

    fn hex4(&mut self) -> Result<u16, ParseError> {
        let part = self.bytes.get(self.at..self.at.saturating_add(4)).ok_or(ParseError::BadEscape)?;
        let mut value: u16 = 0;
        for digit in part {
            let nibble = match digit {
                b'0'..=b'9' => u16::from(digit - b'0'),
                b'a'..=b'f' => u16::from(digit - b'a') + 10,
                b'A'..=b'F' => u16::from(digit - b'A') + 10,
                _ => return Err(ParseError::BadEscape),
            };
            value = value.checked_mul(16).and_then(|n| n.checked_add(nibble)).ok_or(ParseError::BadEscape)?;
        }
        self.at = self.at.saturating_add(4);
        Ok(value)
    }
}
