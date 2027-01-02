//! A small strict JSON decoder that retains a source span on every value and object key.

use std::collections::BTreeMap;

use crate::ast::Span;
use crate::diag::Finding;

use super::{at, error};

#[derive(Clone, Debug)]
pub(crate) enum Json {
    Null(Span),
    Bool(Span, bool),
    Number(Span, u64),
    Text(Span, String),
    Array(Span, Vec<Json>),
    Object(Span, BTreeMap<String, Member>),
}

#[derive(Clone, Debug)]
pub(crate) struct Member {
    pub(crate) key_span: Span,
    pub(crate) value: Json,
}

impl Json {
    #[must_use]
    pub(crate) fn span(&self) -> Span {
        match self {
            Self::Null(span)
            | Self::Bool(span, _)
            | Self::Number(span, _)
            | Self::Text(span, _)
            | Self::Array(span, _)
            | Self::Object(span, _) => *span,
        }
    }
}

pub(crate) struct Decoder<'a> {
    source: &'a str,
    offset: usize,
    depth: usize,
}

pub(crate) fn parse(source: &str) -> Result<Json, Finding> {
    let mut decoder = Decoder {
        source,
        offset: 0,
        depth: 0,
    };
    decoder.space();
    let value = decoder.value()?;
    decoder.space();
    if decoder.offset != source.len() {
        return Err(decoder.fail("trailing", "one JSON value and no trailing text"));
    }
    Ok(value)
}

impl Decoder<'_> {
    fn fail(&self, rule: &str, need: &str) -> Finding {
        error(at(self.source, self.offset), "json", rule, need)
    }

    fn space(&mut self) {
        while self
            .source
            .as_bytes()
            .get(self.offset)
            .is_some_and(u8::is_ascii_whitespace)
        {
            self.offset += 1;
        }
    }

    fn value(&mut self) -> Result<Json, Finding> {
        if self.depth >= 64 {
            return Err(self.fail("depth", "at most 64 nested arrays or objects"));
        }
        self.depth += 1;
        let result = match self.source.as_bytes().get(self.offset).copied() {
            Some(b'n') => self.literal(b"null", Json::Null),
            Some(b't') => self.literal(b"true", |span| Json::Bool(span, true)),
            Some(b'f') => self.literal(b"false", |span| Json::Bool(span, false)),
            Some(b'"') => self.string().map(|(span, text)| Json::Text(span, text)),
            Some(b'[') => self.array(),
            Some(b'{') => self.object(),
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => Err(self.fail(
                "value",
                "null, true, false, a string, number, array or object",
            )),
        };
        self.depth -= 1;
        result
    }

    fn literal(&mut self, word: &[u8], make: impl FnOnce(Span) -> Json) -> Result<Json, Finding> {
        let start = self.offset;
        if self.source.as_bytes().get(start..start + word.len()) == Some(word) {
            self.offset += word.len();
            Ok(make(at(self.source, start)))
        } else {
            Err(self.fail("literal", "a complete JSON literal"))
        }
    }

    fn number(&mut self) -> Result<Json, Finding> {
        let start = self.offset;
        if self.source.as_bytes().get(self.offset) == Some(&b'0') {
            self.offset += 1;
            if self
                .source
                .as_bytes()
                .get(self.offset)
                .is_some_and(u8::is_ascii_digit)
            {
                return Err(self.fail("number", "no leading zero"));
            }
        } else {
            self.digits()?;
        }
        if self
            .source
            .as_bytes()
            .get(self.offset)
            .is_some_and(|b| matches!(b, b'.' | b'e' | b'E'))
        {
            return Err(self.fail("integer", "an unsigned integer, not a fraction or exponent"));
        }
        let text = &self.source[start..self.offset];
        let number = text
            .parse::<u64>()
            .map_err(|_| self.fail("integer", "an integer from 0 through 18446744073709551615"))?;
        Ok(Json::Number(at(self.source, start), number))
    }

    fn digits(&mut self) -> Result<(), Finding> {
        let start = self.offset;
        while self
            .source
            .as_bytes()
            .get(self.offset)
            .is_some_and(u8::is_ascii_digit)
        {
            self.offset += 1;
        }
        if self.offset == start {
            Err(self.fail("number", "one or more digits"))
        } else {
            Ok(())
        }
    }

    fn string(&mut self) -> Result<(Span, String), Finding> {
        let start = self.offset;
        self.offset += 1;
        let mut text = String::new();
        let mut plain = self.offset;
        loop {
            match self.source.as_bytes().get(self.offset).copied() {
                Some(b'"') => {
                    text.push_str(&self.source[plain..self.offset]);
                    self.offset += 1;
                    if text.len() > 65_536 {
                        return Err(error(
                            at(self.source, start),
                            "string",
                            "size",
                            "at most 65536 UTF-8 bytes",
                        ));
                    }
                    return Ok((at(self.source, start), text));
                }
                Some(b'\\') => {
                    text.push_str(&self.source[plain..self.offset]);
                    self.offset += 1;
                    let escape = self
                        .source
                        .as_bytes()
                        .get(self.offset)
                        .copied()
                        .ok_or_else(|| self.fail("string", "a closing quote"))?;
                    self.offset += 1;
                    match escape {
                        b'"' => text.push('"'),
                        b'\\' => text.push('\\'),
                        b'/' => text.push('/'),
                        b'b' => text.push('\u{8}'),
                        b'f' => text.push('\u{c}'),
                        b'n' => text.push('\n'),
                        b'r' => text.push('\r'),
                        b't' => text.push('\t'),
                        b'u' => text.push(self.unicode()?),
                        _ => return Err(self.fail("escape", "a valid JSON escape")),
                    }
                    plain = self.offset;
                }
                Some(0..=0x1f) => return Err(self.fail("string", "no unescaped control character")),
                Some(_) => {
                    let ch = self.source[self.offset..]
                        .chars()
                        .next()
                        .ok_or_else(|| self.fail("string", "valid UTF-8"))?;
                    self.offset += ch.len_utf8();
                }
                None => return Err(self.fail("string", "a closing quote")),
            }
        }
    }

    fn unicode(&mut self) -> Result<char, Finding> {
        let first = self.hex4()?;
        if (0xd800..=0xdbff).contains(&first) {
            if self.source.as_bytes().get(self.offset..self.offset + 2) != Some(b"\\u") {
                return Err(self.fail("unicode", "a high surrogate followed by a low surrogate"));
            }
            self.offset += 2;
            let second = self.hex4()?;
            if !(0xdc00..=0xdfff).contains(&second) {
                return Err(self.fail("unicode", "a low surrogate after a high surrogate"));
            }
            let scalar = 0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00);
            char::from_u32(scalar).ok_or_else(|| self.fail("unicode", "a Unicode scalar value"))
        } else if (0xdc00..=0xdfff).contains(&first) {
            Err(self.fail("unicode", "no unpaired low surrogate"))
        } else {
            char::from_u32(first).ok_or_else(|| self.fail("unicode", "a Unicode scalar value"))
        }
    }

    fn hex4(&mut self) -> Result<u32, Finding> {
        let start = self.offset;
        let end = start.saturating_add(4);
        let digits = self
            .source
            .as_bytes()
            .get(start..end)
            .ok_or_else(|| self.fail("unicode", "four hexadecimal digits"))?;
        let mut value = 0_u32;
        for digit in digits {
            value = value * 16
                + (*digit as char)
                    .to_digit(16)
                    .ok_or_else(|| self.fail("unicode", "four hexadecimal digits"))?;
        }
        self.offset = end;
        Ok(value)
    }

    fn array(&mut self) -> Result<Json, Finding> {
        let start = self.offset;
        self.offset += 1;
        self.space();
        let mut values = Vec::new();
        if self.source.as_bytes().get(self.offset) == Some(&b']') {
            self.offset += 1;
            return Ok(Json::Array(at(self.source, start), values));
        }
        loop {
            self.space();
            values.push(self.value()?);
            self.space();
            match self.source.as_bytes().get(self.offset) {
                Some(b',') => self.offset += 1,
                Some(b']') => {
                    self.offset += 1;
                    return Ok(Json::Array(at(self.source, start), values));
                }
                _ => return Err(self.fail("array", "comma-separated values and a closing bracket")),
            }
        }
    }

    fn object(&mut self) -> Result<Json, Finding> {
        let start = self.offset;
        self.offset += 1;
        self.space();
        let mut values = BTreeMap::new();
        if self.source.as_bytes().get(self.offset) == Some(&b'}') {
            self.offset += 1;
            return Ok(Json::Object(at(self.source, start), values));
        }
        loop {
            self.space();
            let (key_span, key) = if self.source.as_bytes().get(self.offset) == Some(&b'"') {
                self.string()?
            } else {
                return Err(self.fail("object", "a quoted member name"));
            };
            self.space();
            if self.source.as_bytes().get(self.offset) != Some(&b':') {
                return Err(self.fail("object", "a colon after the member name"));
            }
            self.offset += 1;
            self.space();
            let value = self.value()?;
            if values
                .insert(
                    key.clone(),
                    Member {
                        key_span,
                        value,
                    },
                )
                .is_some()
            {
                return Err(error(
                    key_span,
                    &key,
                    "repeated",
                    "each JSON object key at most once",
                ));
            }
            self.space();
            match self.source.as_bytes().get(self.offset) {
                Some(b',') => self.offset += 1,
                Some(b'}') => {
                    self.offset += 1;
                    return Ok(Json::Object(at(self.source, start), values));
                }
                _ => return Err(self.fail("object", "comma-separated members and a closing brace")),
            }
        }
    }
}
