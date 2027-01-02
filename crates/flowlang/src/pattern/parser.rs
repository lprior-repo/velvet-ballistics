//! Recursive-descent parser for the pattern grammar in the specification.

use super::LangError;
use super::range::{CharRange, MAX_SCALAR, SURROGATE_END, SURROGATE_START, complement, normalize};

pub(super) const MAX_COUNT: u32 = 1_000;
pub(super) const MAX_POSITIONS: u64 = 4_096;

#[derive(Clone, Debug)]
pub(super) enum Ast {
    Empty,
    Chars(Vec<CharRange>),
    Cat(Vec<Ast>),
    Alt(Vec<Ast>),
    Repeat {
        node: Box<Ast>,
        min: u32,
        max: Option<u32>,
    },
}

impl Ast {
    /// Single-character parts after counted repetitions are written out.
    /// `*` and `+` each have one written-out character position.
    pub(super) fn positions(&self) -> Result<u64, LangError> {
        let count = match self {
            Self::Empty => 0,
            Self::Chars(_) => 1,
            Self::Cat(nodes) | Self::Alt(nodes) => {
                let mut total = 0_u64;
                for node in nodes {
                    total = total
                        .checked_add(node.positions()?)
                        .ok_or(LangError::Syntax)?;
                }
                total
            }
            Self::Repeat { node, min, max } => {
                let repetitions = match max {
                    Some(max) => u64::from(*max),
                    None => u64::from(*min).checked_add(1).ok_or(LangError::Syntax)?,
                };
                node.positions()?
                    .checked_mul(repetitions)
                    .ok_or(LangError::Syntax)?
            }
        };
        if count > MAX_POSITIONS {
            Err(LangError::Syntax)
        } else {
            Ok(count)
        }
    }
}

pub(super) fn parse(text: &str) -> Result<Ast, LangError> {
    let mut parser = Parser { text, cursor: 0 };
    let ast = parser.pattern()?;
    if parser.peek().is_some() {
        return Err(LangError::Syntax);
    }
    let _ = ast.positions()?;
    Ok(ast)
}

struct Parser<'a> {
    text: &'a str,
    cursor: usize,
}

impl Parser<'_> {
    fn pattern(&mut self) -> Result<Ast, LangError> {
        let mut alternatives = vec![self.branch()?];
        while self.peek() == Some('|') {
            self.advance()?;
            alternatives.push(self.branch()?);
        }
        if alternatives.len() == 1 {
            alternatives.pop().ok_or(LangError::Syntax)
        } else {
            Ok(Ast::Alt(alternatives))
        }
    }

    fn branch(&mut self) -> Result<Ast, LangError> {
        let mut pieces = Vec::new();
        loop {
            match self.peek() {
                None | Some('|') | Some(')') => break,
                _ => pieces.push(self.piece()?),
            }
        }
        match pieces.len() {
            0 => Ok(Ast::Empty),
            1 => pieces.pop().ok_or(LangError::Syntax),
            _ => Ok(Ast::Cat(pieces)),
        }
    }

    fn piece(&mut self) -> Result<Ast, LangError> {
        let unit = self.unit()?;
        let repetition = match self.peek() {
            Some('*') => {
                self.advance()?;
                Some((0, None))
            }
            Some('+') => {
                self.advance()?;
                Some((1, None))
            }
            Some('?') => {
                self.advance()?;
                Some((0, Some(1)))
            }
            Some('{') => Some(self.counted()?),
            _ => None,
        };
        match repetition {
            None => Ok(unit),
            Some((min, max)) => Ok(Ast::Repeat {
                node: Box::new(unit),
                min,
                max,
            }),
        }
    }

    fn unit(&mut self) -> Result<Ast, LangError> {
        let c = self.peek().ok_or(LangError::Syntax)?;
        self.advance()?;
        match c {
            '.' => Ok(Ast::Chars(CharRange::all())),
            '(' => {
                let node = self.pattern()?;
                if self.peek() != Some(')') {
                    return Err(LangError::Syntax);
                }
                self.advance()?;
                Ok(node)
            }
            '[' => self.class(),
            '\\' => {
                self.cursor = self.cursor.checked_sub(1).ok_or(LangError::Syntax)?;
                Ok(Ast::Chars(self.escape()?))
            }
            '*' | '+' | '?' | '{' | '}' | ')' | '|' => Err(LangError::Syntax),
            _ => Ok(Ast::Chars(vec![CharRange::singleton(c)])),
        }
    }

    fn counted(&mut self) -> Result<(u32, Option<u32>), LangError> {
        self.advance()?;
        let min = self.unsigned()?;
        let max = match self.peek() {
            Some('}') => {
                self.advance()?;
                Some(min)
            }
            Some(',') => {
                self.advance()?;
                if self.peek() == Some('}') {
                    self.advance()?;
                    None
                } else {
                    let max = self.unsigned()?;
                    if self.peek() != Some('}') {
                        return Err(LangError::Syntax);
                    }
                    self.advance()?;
                    Some(max)
                }
            }
            _ => return Err(LangError::Syntax),
        };
        if max.is_some_and(|max| max < min) {
            return Err(LangError::Syntax);
        }
        Ok((min, max))
    }

    fn unsigned(&mut self) -> Result<u32, LangError> {
        let start = self.cursor;
        let mut value = 0_u32;
        while let Some(c) = self.peek() {
            if !c.is_ascii_digit() {
                break;
            }
            self.advance()?;
            let digit = c.to_digit(10).ok_or(LangError::Syntax)?;
            value = value
                .checked_mul(10)
                .and_then(|n| n.checked_add(digit))
                .ok_or(LangError::Syntax)?;
            if value > MAX_COUNT {
                return Err(LangError::Syntax);
            }
        }
        if self.cursor == start {
            Err(LangError::Syntax)
        } else {
            Ok(value)
        }
    }

    fn class(&mut self) -> Result<Ast, LangError> {
        let negated = self.peek() == Some('^');
        if negated {
            self.advance()?;
        }
        let mut ranges = Vec::new();
        let mut items = 0_u64;
        while self.peek() != Some(']') {
            if self.peek().is_none() {
                return Err(LangError::Syntax);
            }
            items = items.checked_add(1).ok_or(LangError::Syntax)?;
            if self.peek() == Some('\\') {
                ranges.extend(self.escape()?);
                continue;
            }
            let first = self.class_char()?;
            if self.peek() == Some('-') {
                self.advance()?;
                let second = self.class_char()?;
                ranges.extend(scalar_range(first, second)?);
            } else {
                ranges.push(CharRange::singleton(first));
            }
        }
        self.advance()?;
        if items == 0 {
            return Err(LangError::Syntax);
        }
        let ranges = normalize(ranges);
        Ok(Ast::Chars(if negated {
            complement(&ranges)
        } else {
            ranges
        }))
    }

    fn class_char(&mut self) -> Result<char, LangError> {
        let c = self.peek().ok_or(LangError::Syntax)?;
        if matches!(c, ']' | '\\' | '^' | '-') {
            return Err(LangError::Syntax);
        }
        self.advance()?;
        Ok(c)
    }

    fn escape(&mut self) -> Result<Vec<CharRange>, LangError> {
        if self.peek() != Some('\\') {
            return Err(LangError::Syntax);
        }
        self.advance()?;
        let c = self.peek().ok_or(LangError::Syntax)?;
        self.advance()?;
        match c {
            'd' => scalar_range('0', '9'),
            'w' => Ok(vec![
                CharRange {
                    lo: u32::from('A'),
                    hi: u32::from('Z'),
                },
                CharRange {
                    lo: u32::from('a'),
                    hi: u32::from('z'),
                },
                CharRange {
                    lo: u32::from('0'),
                    hi: u32::from('9'),
                },
                CharRange::singleton('_'),
            ]),
            's' => Ok(vec![
                CharRange::singleton(' '),
                CharRange::singleton('\t'),
                CharRange::singleton('\n'),
                CharRange::singleton('\r'),
            ]),
            '\\' | '.' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '^' | '-' => {
                Ok(vec![CharRange::singleton(c)])
            }
            _ => Err(LangError::Syntax),
        }
    }

    fn peek(&self) -> Option<char> {
        let tail = self.text.get(self.cursor..)?;
        tail.chars().next()
    }

    fn advance(&mut self) -> Result<(), LangError> {
        let len = self.peek().ok_or(LangError::Syntax)?.len_utf8();
        self.cursor = self.cursor.checked_add(len).ok_or(LangError::Syntax)?;
        Ok(())
    }
}

fn scalar_range(lo: char, hi: char) -> Result<Vec<CharRange>, LangError> {
    let a = u32::from(lo);
    let b = u32::from(hi);
    if a > b {
        return Err(LangError::Syntax);
    }
    let mut result = Vec::new();
    if a < SURROGATE_START {
        let end = b.min(SURROGATE_START - 1);
        if let Some(range) = CharRange::new(a, end) {
            result.push(range);
        }
    }
    if b >= SURROGATE_END {
        let start = a.max(SURROGATE_END);
        if let Some(range) = CharRange::new(start, b.min(MAX_SCALAR)) {
            result.push(range);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grammar_edges_and_leading_zeroes() -> Result<(), String> {
        for valid in [
            "",
            "a|",
            "|a",
            "()",
            "a{0001}",
            "a{0000,0002}",
            "[\\-]",
            "[^a]",
        ] {
            if parse(valid).is_err() {
                return Err(format!("valid pattern rejected: {valid}"));
            }
        }
        for invalid in [
            "[]", "[^]", "[a", "a**", "a{2,1}", "a{1001}", "a{", "[z-a]", "\\x",
        ] {
            if parse(invalid).is_ok() {
                return Err(format!("invalid pattern accepted: {invalid}"));
            }
        }
        Ok(())
    }
}
