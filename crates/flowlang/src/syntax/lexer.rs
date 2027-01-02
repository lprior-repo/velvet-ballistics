use crate::{
    ast::{Comment, Span},
    diag::{Code, Finding, Phase},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TokenKind {
    Name,
    Word,
    TypeName,
    Number,
    Decimal,
    Duration,
    Text,
    Symbol,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Token {
    pub kind: TokenKind,
    pub text: String,
    pub span: Span,
}

impl Token {
    pub(crate) fn is(&self, text: &str) -> bool {
        self.text == text
    }
}

pub(crate) fn finding(code: Code, span: Span, field: &str, rule: &str, need: &str) -> Finding {
    Finding {
        code,
        at: "-".to_owned(),
        span,
        field: field.to_owned(),
        rule: rule.to_owned(),
        need: need.to_owned(),
    }
}

pub(crate) fn syntax(span: Span, rule: &str) -> Finding {
    finding(Code::Syntax, span, "-", rule, "source matches Appendix E")
}

pub(crate) fn size(span: Span, rule: &str) -> Finding {
    finding(Code::Size, span, "-", rule, "source is within the stated limit")
}

pub(crate) fn add(findings: &mut Vec<Finding>, finding: Finding) {
    if findings.len() < 64 {
        findings.push(finding);
    }
}

pub(crate) fn sorted(findings: &mut Vec<Finding>) {
    findings.sort_by_key(|finding| (finding.span, finding.code));
    findings.truncate(64);
}

pub(crate) struct Cursor<'a> {
    pub tokens: &'a [Token],
    pub pos: usize,
    pub findings: Vec<Finding>,
}

impl<'a> Cursor<'a> {
    pub(crate) fn new(tokens: &'a [Token]) -> Self {
        Self {
            tokens,
            pos: 0,
            findings: Vec::new(),
        }
    }

    pub(crate) fn peek(&self) -> Option<&'a Token> {
        self.tokens.get(self.pos)
    }

    pub(crate) fn peek_is(&self, text: &str) -> bool {
        self.peek().is_some_and(|token| token.is(text))
    }

    pub(crate) fn peek_kind(&self, kind: TokenKind) -> bool {
        self.peek().is_some_and(|token| token.kind == kind)
    }

    pub(crate) fn span(&self) -> Span {
        self.peek().map_or(Span::default(), |token| token.span)
    }

    pub(crate) fn bump(&mut self) -> Option<&'a Token> {
        let token = self.tokens.get(self.pos);
        if token.is_some() {
            self.pos = self.pos.saturating_add(1);
        }
        token
    }

    pub(crate) fn eat(&mut self, text: &str) -> Option<&'a Token> {
        if self.peek_is(text) {
            self.bump()
        } else {
            None
        }
    }

    pub(crate) fn expect(&mut self, text: &str) -> Result<&'a Token, ()> {
        self.eat(text).ok_or_else(|| {
            let span = self.span();
            add(&mut self.findings, syntax(span, "expected token"));
        })
    }

    pub(crate) fn expect_name(&mut self) -> Result<crate::ast::Name, ()> {
        let token = self.bump().ok_or_else(|| {
            let span = self.span();
            add(&mut self.findings, syntax(span, "expected name"));
        })?;
        if token.kind != TokenKind::Name {
            add(&mut self.findings, syntax(token.span, "expected name"));
            return Err(());
        }
        Ok(crate::ast::Name {
            text: token.text.clone(),
            span: token.span,
        })
    }

    pub(crate) fn expect_type_name(&mut self) -> Result<crate::ast::Name, ()> {
        let token = self.bump().ok_or_else(|| {
            let span = self.span();
            add(&mut self.findings, syntax(span, "expected type name"));
        })?;
        if token.kind != TokenKind::TypeName {
            add(&mut self.findings, syntax(token.span, "expected type name"));
            return Err(());
        }
        Ok(crate::ast::Name {
            text: token
                .text
                .strip_prefix('#')
                .unwrap_or(token.text.as_str())
                .to_owned(),
            span: token.span,
        })
    }

    pub(crate) fn expect_word(&mut self, word: &str) -> Result<(), ()> {
        let token = self.bump().ok_or_else(|| {
            let span = self.span();
            add(&mut self.findings, syntax(span, "expected word"));
        })?;
        if token.kind != TokenKind::Word || token.text != word {
            add(&mut self.findings, syntax(token.span, "expected word"));
            return Err(());
        }
        Ok(())
    }

    pub(crate) fn finish(&mut self) -> Result<(), ()> {
        if let Some(token) = self.peek() {
            add(&mut self.findings, syntax(token.span, "unexpected trailing token"));
            Err(())
        } else {
            Ok(())
        }
    }

    pub(crate) fn result<T>(mut self, value: T) -> Phase<T> {
        sorted(&mut self.findings);
        if self.findings.is_empty() {
            Ok(value)
        } else {
            Err(self.findings)
        }
    }
}

pub(crate) struct Lexer<'a> {
    input: &'a str,
    pos: usize,
    line: u32,
    column: u32,
    tokens: Vec<Token>,
    findings: Vec<Finding>,
    comments: &'a [Comment],
    next_comment: usize,
}

impl<'a> Lexer<'a> {
    pub(crate) fn new(input: &'a str) -> Self {
        Self::with_comments(input, &[])
    }

    pub(crate) fn with_comments(input: &'a str, comments: &'a [Comment]) -> Self {
        Self {
            input,
            pos: 0,
            line: 1,
            column: 1,
            tokens: Vec::new(),
            findings: Vec::new(),
            comments,
            next_comment: 0,
        }
    }

    pub(crate) fn lex(mut self) -> Phase<Vec<Token>> {
        while let Some(ch) = self.rest().and_then(|text| text.chars().next()) {
            if self.column == 1 && self.rest().is_some_and(|text| text.starts_with("//")) {
                self.skip_comment();
                continue;
            }
            if matches!(ch, ' ' | '\n' | '\r') {
                self.bump_newline();
                continue;
            }
            if ch <= '\u{1f}' || ch == '\u{7f}' {
                let start = self.span();
                add(
                    &mut self.findings,
                    syntax(start, "control character is forbidden"),
                );
                self.bump_char();
                continue;
            }
            let start = self.span();
            if self.next_token(start).is_err() {
                self.skip_invalid(start);
            }
        }
        sorted(&mut self.findings);
        if self.findings.is_empty() {
            Ok(self.tokens)
        } else {
            Err(self.findings)
        }
    }

    fn rest(&self) -> Option<&'a str> {
        self.input.get(self.pos..)
    }

    fn span(&self) -> Span {
        Span {
            line: self.line,
            column: self.column,
        }
    }

    fn bump_char(&mut self) -> Option<char> {
        let ch = self.rest()?.chars().next()?;
        let width = u32::try_from(ch.len_utf8()).ok()?;
        self.pos = self.pos.checked_add(ch.len_utf8())?;
        self.column = self.column.checked_add(width)?;
        Some(ch)
    }

    fn bump_newline(&mut self) -> Option<char> {
        let ch = self.bump_char()?;
        if ch == '\n' {
            self.line = self.line.checked_add(1)?;
            self.column = 1;
            self.skip_comment_lines();
        }
        Some(ch)
    }

    fn skip_comment_lines(&mut self) {
        loop {
            let Some(comment) = self.comments.get(self.next_comment) else {
                break;
            };
            if comment.line < self.line {
                self.next_comment = self.next_comment.saturating_add(1);
            } else if comment.line == self.line {
                self.line = self.line.saturating_add(1);
                self.next_comment = self.next_comment.saturating_add(1);
            } else {
                break;
            }
        }
    }

    fn skip_comment(&mut self) {
        while self.rest().and_then(|text| text.chars().next()).is_some() {
            if self.bump_newline() == Some('\n') {
                break;
            }
        }
    }

    fn next_token(&mut self, start: Span) -> Result<(), ()> {
        let rest = self.rest().ok_or(())?;
        if rest.starts_with('#') {
            self.bump_char();
            let name = self.take_name(start)?;
            if name.is_empty() {
                add(&mut self.findings, syntax(start, "type name requires a lowercase name"));
                return Err(());
            }
            self.tokens.push(Token {
                kind: TokenKind::TypeName,
                text: format!("#{name}"),
                span: start,
            });
            return Ok(());
        }
        if rest.starts_with('"') {
            return self.take_text(start);
        }
        if rest.starts_with(|ch: char| ch.is_ascii_digit()) {
            return self.take_number(start);
        }
        if rest.starts_with(|ch: char| ch == '_') {
            if rest.starts_with("_|") {
                return self.take_symbol(start, "_|");
            }
            self.bump_char();
            self.tokens.push(Token {
                kind: TokenKind::Symbol,
                text: "_".to_owned(),
                span: start,
            });
            return Ok(());
        }
        if rest.starts_with(|ch: char| ch.is_ascii_lowercase()) {
            let name = self.take_name(start)?;
            self.tokens.push(Token {
                kind: TokenKind::Name,
                text: name,
                span: start,
            });
            return Ok(());
        }
        if rest.starts_with(|ch: char| ch.is_ascii_uppercase()) {
            let word = self.take_word(start)?;
            self.tokens.push(Token {
                kind: TokenKind::Word,
                text: word,
                span: start,
            });
            return Ok(());
        }
        const SYMBOLS: &[&str] = &["...", "..", "=~", "!~", "==", "!=", "<=", ">=", "&&", "||"];
        for symbol in SYMBOLS {
            if rest.starts_with(symbol) {
                return self.take_symbol(start, symbol);
            }
        }
        if "{}[](),:&|?*+-/%!<>.#=@".contains(rest.chars().next().unwrap_or('\0')) {
            let ch = self.bump_char().ok_or(())?;
            self.tokens.push(Token {
                kind: TokenKind::Symbol,
                text: ch.to_string(),
                span: start,
            });
            return Ok(());
        }
        Err(())
    }

    fn take_symbol(&mut self, start: Span, symbol: &str) -> Result<(), ()> {
        for _ in symbol.chars() {
            self.bump_char().ok_or(())?;
        }
        self.tokens.push(Token {
            kind: TokenKind::Symbol,
            text: symbol.to_owned(),
            span: start,
        });
        Ok(())
    }

    fn take_name(&mut self, start: Span) -> Result<String, ()> {
        let mut name = String::new();
        while let Some(ch) = self.rest().and_then(|text| text.chars().next()) {
            if !(ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_') {
                break;
            }
            name.push(ch);
            self.bump_char().ok_or(())?;
        }
        if name.len() > 64 {
            add(&mut self.findings, size(start, "name is at most 64 bytes"));
            return Err(());
        }
        if name.ends_with("__") {
            add(
                &mut self.findings,
                syntax(start, "name does not end in two underscores"),
            );
            return Err(());
        }
        Ok(name)
    }

    fn take_word(&mut self, start: Span) -> Result<String, ()> {
        let mut word = String::new();
        while let Some(ch) = self.rest().and_then(|text| text.chars().next()) {
            if !(ch.is_ascii_alphanumeric() || ch == '_') {
                break;
            }
            word.push(ch);
            self.bump_char().ok_or(())?;
        }
        if word.len() > 64 {
            add(
                &mut self.findings,
                size(start, "error code or word is at most 64 bytes"),
            );
            return Err(());
        }
        Ok(word)
    }

    fn take_number(&mut self, start: Span) -> Result<(), ()> {
        let mut text = String::new();
        while self
            .rest()
            .and_then(|rest| rest.chars().next())
            .is_some_and(|ch| ch.is_ascii_digit())
        {
            let ch = self.bump_char().ok_or(())?;
            text.push(ch);
        }
        let digits = text.len();
        let mut kind = TokenKind::Number;
        if self.rest().is_some_and(|rest| rest.starts_with('.'))
            && self
                .input
                .get(self.pos.saturating_add(1)..)
                .and_then(|rest| rest.chars().next())
                .is_some_and(|ch| ch.is_ascii_digit())
        {
            kind = TokenKind::Decimal;
            text.push(self.bump_char().ok_or(())?);
            while self
                .rest()
                .and_then(|rest| rest.chars().next())
                .is_some_and(|ch| ch.is_ascii_digit())
            {
                let ch = self.bump_char().ok_or(())?;
                text.push(ch);
            }
            text = canonical_decimal(&text);
        } else if self.rest().is_some_and(|rest| rest.starts_with("ms")) {
            kind = TokenKind::Duration;
            text.push_str("ms");
            self.bump_char().ok_or(())?;
            self.bump_char().ok_or(())?;
        } else if self.rest().is_some_and(|rest| rest.starts_with('s')) {
            kind = TokenKind::Duration;
            text.push(self.bump_char().ok_or(())?);
        }
        if text.len() > 64 {
            add(&mut self.findings, size(start, "numeric token is at most 64 bytes"));
            return Err(());
        }
        if digits > 1 && text.starts_with('0') {
            add(&mut self.findings, syntax(start, "unsigned has no leading zero"));
            return Err(());
        }
        if kind == TokenKind::Duration && text.starts_with('0') {
            add(&mut self.findings, syntax(start, "span is positive"));
            return Err(());
        }
        self.tokens.push(Token {
            kind,
            text,
            span: start,
        });
        Ok(())
    }

    fn take_text(&mut self, start: Span) -> Result<(), ()> {
        self.bump_char().ok_or(())?;
        let mut text = String::new();
        loop {
            let ch = self.bump_char().ok_or_else(|| {
                add(
                    &mut self.findings,
                    syntax(start, "text literal is terminated"),
                );
            })?;
            match ch {
                '"' => break,
                '\\' => {
                    let escaped = self.bump_char().ok_or(())?;
                    let decoded = match escaped {
                        '\\' => '\\',
                        '"' => '"',
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        _ => {
                            add(&mut self.findings, syntax(start, "invalid text escape"));
                            return Err(());
                        }
                    };
                    text.push(decoded);
                }
                '\n' | '\r' | '\t' => {
                    add(&mut self.findings, syntax(start, "raw control in text"));
                    return Err(());
                }
                _ if ch <= '\u{1f}' || ch == '\u{7f}' => {
                    add(&mut self.findings, syntax(start, "raw control in text"));
                    return Err(());
                }
                _ => text.push(ch),
            }
        }
        self.tokens.push(Token {
            kind: TokenKind::Text,
            text,
            span: start,
        });
        Ok(())
    }

    fn skip_invalid(&mut self, start: Span) {
        if self.findings.last().is_none_or(|finding| finding.span != start) {
            add(&mut self.findings, syntax(start, "invalid token"));
        }
        if let Some(ch) = self.bump_char() {
            if ch == '\n' {
                self.line = self.line.saturating_add(1);
                self.column = 1;
                self.skip_comment_lines();
            }
        }
    }
}

fn canonical_decimal(text: &str) -> String {
    let Some((whole, fraction)) = text.split_once('.') else {
        return text.to_owned();
    };
    let trimmed = fraction.trim_end_matches('0');
    if trimmed.is_empty() {
        format!("{whole}.0")
    } else {
        format!("{whole}.{trimmed}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_keep_original_lines() {
        let comments = vec![
            Comment {
                line: 2,
                text: " one".to_owned(),
            },
            Comment {
                line: 3,
                text: " two".to_owned(),
            },
        ];
        let tokens = Lexer::with_comments("wf\nroot\n", &comments).lex();
        let Ok(tokens) = tokens else {
            assert!(false, "lexing failed");
            return;
        };
        assert_eq!(tokens.get(1).map(|token| token.span.line), Some(4));
    }

    #[test]
    fn refuses_redaction_placeholder() {
        let marker = format!("{}redacted{}", "*".repeat(2), "*".repeat(2));
        let Err(findings) = Lexer::new(&marker).lex() else {
            assert!(false, "placeholder was accepted");
            return;
        };
        assert!(findings.iter().any(|finding| finding.code == Code::Syntax));
    }

    #[test]
    fn decimals_are_canonical_and_controls_are_refused() {
        let Ok(tokens) = Lexer::new("1.50 1.0").lex() else {
            assert!(false, "lexing failed");
            return;
        };
        assert_eq!(
            tokens.first().map(|token| token.text.as_str()),
            Some("1.5")
        );
        assert_eq!(
            tokens.get(1).map(|token| token.text.as_str()),
            Some("1.0")
        );
        assert!(Lexer::new("\"a\0b\"").lex().is_err());
        assert!(Lexer::new("01").lex().is_err());
        assert!(Lexer::new("0s").lex().is_err());
    }
}
