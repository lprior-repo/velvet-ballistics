//! Closed JSON subset for host grants. No floats, duplicate members or extensions.
use crate::{Check, need};
use std::collections::BTreeMap;
type Object = BTreeMap<String, Json>;
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Json {
    Object(Object, usize),
    Array(Vec<Json>),
    Text(String),
    Int(i64),
    Bool(bool),
    Null,
}

impl Json {
    pub fn object(&self) -> Check<&Object> {
        if let Self::Object(v, _) = self {
            Ok(v)
        } else {
            Err("E_OBJECT")
        }
    }
    pub fn array(&self) -> Check<&[Self]> {
        if let Self::Array(v) = self {
            Ok(v)
        } else {
            Err("E_ARRAY")
        }
    }
    pub fn text(&self) -> Check<&str> {
        if let Self::Text(v) = self {
            Ok(v)
        } else {
            Err("E_STRING")
        }
    }
    pub fn int(&self) -> Check<i64> {
        if let Self::Int(n) = self {
            Ok(*n)
        } else {
            Err("E_INT")
        }
    }
    pub fn boolean(&self) -> Check<bool> {
        if let Self::Bool(n) = self {
            Ok(*n)
        } else {
            Err("E_BOOL")
        }
    }
    pub fn key(&self, k: &str) -> Check<&Self> {
        self.object()?.get(k).ok_or("E_KEY")
    }
    pub fn keys(&self, names: &[&str]) -> Check<()> {
        let map = self.object()?;
        need(
            map.len() == names.len() && names.iter().all(|k| map.contains_key(*k)),
            "E_KEYS",
        )
    }
    pub(crate) fn object_bytes(&self) -> Check<usize> {
        if let Self::Object(_, n) = self {
            Ok(*n)
        } else {
            Err("E_OBJECT")
        }
    }
    pub fn parse(raw: &str) -> Check<Self> {
        need(raw.len() <= 4_194_304, "E_SIZE")?;
        let mut r = Reader(raw);
        let mut stack = Vec::new();
        for _ in 0..262_144 {
            r.ws();
            let k = key(&mut r, stack.last())?;
            if r.0.starts_with(['{', '[']) {
                need(stack.len() < 48, "E_DEPTH")?;
            }
            let start = r.0.len();
            let token = r.token()?;
            let mut val = match token {
                Token::Leaf(v) => v,
                Token::Open(mut v) => {
                    if let Self::Object(_, size) = &mut v {
                        *size = start;
                    }
                    need(stack.len() < 48, "E_DEPTH")?;
                    stack.push((k, v));
                    continue;
                }
            };
            let mut slot = k;
            for _ in 0..=48 {
                let Some((_, parent)) = stack.last_mut() else {
                    r.ws();
                    need(r.0.is_empty(), "E_TRAILING")?;
                    return Ok(val);
                };
                let close = push(parent, slot, val)?;
                r.ws();
                if r.take(",") {
                    break;
                }
                need(r.take(close), "E_DELIMITER")?;
                (slot, val) = stack.pop().ok_or("E_DEPTH")?;
                if let Self::Object(_, size) = &mut val {
                    *size = size.checked_sub(r.0.len()).ok_or("E_SIZE")?;
                }
            }
        }
        Err("E_SIZE")
    }
}
fn key(r: &mut Reader<'_>, parent: Option<&(String, Json)>) -> Check<String> {
    if matches!(parent, Some((_, Json::Object(..)))) {
        let s = r.string()?;
        r.ws();
        need(r.take(":"), "E_COLON")?;
        r.ws();
        return Ok(s);
    }
    Ok(String::new())
}
fn push(parent: &mut Json, k: String, v: Json) -> Check<&'static str> {
    match parent {
        Json::Object(map, _) => {
            need(
                map.len() < 4096 && map.insert(k, v).is_none(),
                "E_DUPLICATE",
            )?;
            Ok("}")
        }
        Json::Array(a) => {
            need(a.len() < 4096, "E_SIZE")?;
            a.push(v);
            Ok("]")
        }
        _ => Err("E_PARENT"),
    }
}
enum Token {
    Leaf(Json),
    Open(Json),
}
struct Reader<'a>(&'a str);
impl Reader<'_> {
    fn ws(&mut self) {
        self.0 = self.0.trim_start_matches([' ', '\r', '\n', '\t']);
    }
    fn take(&mut self, s: &str) -> bool {
        if let Some(rest) = self.0.strip_prefix(s) {
            self.0 = rest;
            true
        } else {
            false
        }
    }
    fn token(&mut self) -> Check<Token> {
        for (open, close) in [("{", "}"), ("[", "]")] {
            if self.take(open) {
                self.ws();
                let v = if open == "{" {
                    Json::Object(Object::new(), 0)
                } else {
                    Json::Array(Vec::new())
                };
                return Ok(if self.take(close) {
                    Token::Leaf(v)
                } else {
                    Token::Open(v)
                });
            }
        }
        if self.0.starts_with('"') {
            return Ok(Token::Leaf(Json::Text(self.string()?)));
        }
        for (s, v) in [
            ("true", Json::Bool(true)),
            ("false", Json::Bool(false)),
            ("null", Json::Null),
        ] {
            if self.take(s) {
                return Ok(Token::Leaf(v));
            }
        }
        let n = self
            .0
            .bytes()
            .take_while(|c| c.is_ascii_digit() || *c == b'-')
            .count();
        let (digits, tail) = self.0.split_at_checked(n).ok_or("E_NUMBER")?;
        let x = digits.parse::<i64>().map_err(|_| "E_NUMBER")?;
        need(digits == x.to_string(), "E_NUMBER")?;
        self.0 = tail;
        Ok(Token::Leaf(Json::Int(x)))
    }
    fn next(&mut self) -> Check<char> {
        let mut chars = self.0.chars();
        let c = chars.next().ok_or("E_EOF")?;
        self.0 = chars.as_str();
        Ok(c)
    }
    fn string(&mut self) -> Check<String> {
        need(self.take("\""), "E_STRING")?;
        let mut s = String::new();
        for _ in 0..=self.0.len() {
            match self.next()? {
                '"' => return Ok(s),
                '\\' => s.push(self.escape()?),
                c if c >= ' ' => s.push(c),
                _ => return Err("E_CONTROL"),
            }
        }
        Err("E_EOF")
    }
    fn hex(&mut self) -> Check<u32> {
        let (digits, rest) = self.0.split_at_checked(4).ok_or("E_HEX")?;
        need(digits.bytes().all(|x| x.is_ascii_hexdigit()), "E_HEX")?;
        self.0 = rest;
        u32::from_str_radix(digits, 16).map_err(|_| "E_HEX")
    }
    fn escape(&mut self) -> Check<char> {
        match self.next()? {
            x @ ('"' | '/' | '\\') => Ok(x),
            'n' => Ok('\n'),
            't' => Ok('\t'),
            'r' => Ok('\r'),
            'b' => Ok('\x08'),
            'f' => Ok('\x0c'),
            'u' => {
                let mut n = self.hex()?;
                if (0xd800..=0xdbff).contains(&n) {
                    need(self.take("\\u"), "E_PAIR")?;
                    let low = self.hex()?;
                    need((0xdc00..=0xdfff).contains(&low), "E_PAIR")?;
                    n = 0x10000u32
                        .checked_add(((n & 1023) << 10) | (low & 1023))
                        .ok_or("E_PAIR")?;
                }
                char::from_u32(n).ok_or("E_UNICODE")
            }
            _ => Err("E_ESCAPE"),
        }
    }
}
