use crate::{
    ast::{Arm, BinOp, Binding, CasePattern, Expr, ExprNode, MacroOp, Name, RelOp, Span},
    diag::{Code, Phase},
};

use super::lexer::{Cursor, Lexer, TokenKind, finding, size, syntax};

const MAX_DEPTH: usize = 32;
const MAX_TOKENS: usize = 128;
const MAX_PARENS: usize = 16;

pub(crate) struct ExprParser<'a, 'b> {
    pub cursor: &'b mut Cursor<'a>,
    pub tokens: usize,
}

impl<'a, 'b> ExprParser<'a, 'b> {
    pub(crate) fn new(cursor: &'b mut Cursor<'a>) -> Self {
        Self { cursor, tokens: 0 }
    }

    pub(crate) fn parse(&mut self) -> Result<Expr, ()> {
        self.expr(0, 0)
    }

    fn count(&mut self) -> Result<(), ()> {
        self.tokens = self.tokens.saturating_add(1);
        if self.tokens > MAX_TOKENS {
            let span = self.cursor.span();
            self.cursor
                .findings
                .push(size(span, "expression has at most 128 tokens"));
            return Err(());
        }
        Ok(())
    }

    fn expr(&mut self, depth: usize, parens: usize) -> Result<Expr, ()> {
        self.guard(depth, parens)?;
        self.count()?;
        let mut condition = self.or(depth, parens)?;
        if self.cursor.eat("?").is_some() {
            let yes = self.expr(depth.saturating_add(1), parens)?;
            self.cursor.expect(":")?;
            let no = self.expr(depth.saturating_add(1), parens)?;
            let span = condition.span;
            condition = Expr {
                node: ExprNode::If(Box::new(condition), Box::new(yes), Box::new(no)),
                span,
            };
        }
        Ok(condition)
    }

    fn guard(&mut self, depth: usize, parens: usize) -> Result<(), ()> {
        if depth > MAX_DEPTH || parens > MAX_PARENS {
            let span = self.cursor.span();
            self.cursor
                .findings
                .push(size(span, "expression nesting is within its limit"));
            Err(())
        } else {
            Ok(())
        }
    }

    fn or(&mut self, depth: usize, parens: usize) -> Result<Expr, ()> {
        let mut left = self.and(depth, parens)?;
        while self.cursor.eat("||").is_some() {
            let right = self.and(depth.saturating_add(1), parens)?;
            left = binary(BinOp::Or, left, right);
        }
        Ok(left)
    }

    fn and(&mut self, depth: usize, parens: usize) -> Result<Expr, ()> {
        let mut left = self.compare(depth, parens)?;
        while self.cursor.eat("&&").is_some() {
            let right = self.compare(depth.saturating_add(1), parens)?;
            left = binary(BinOp::And, left, right);
        }
        Ok(left)
    }

    fn compare(&mut self, depth: usize, parens: usize) -> Result<Expr, ()> {
        let left = self.sum(depth, parens)?;
        let op = rel_op(self.cursor.peek().map(|token| token.text.as_str()));
        if let Some(op) = op {
            self.cursor.bump();
            let right = self.sum(depth.saturating_add(1), parens)?;
            if rel_op(self.cursor.peek().map(|token| token.text.as_str())).is_some() {
                self.cursor
                    .findings
                    .push(syntax(self.cursor.span(), "comparisons do not chain"));
                return Err(());
            }
            Ok(binary(BinOp::Rel(op), left, right))
        } else {
            Ok(left)
        }
    }

    fn sum(&mut self, depth: usize, parens: usize) -> Result<Expr, ()> {
        let mut left = self.product(depth, parens)?;
        loop {
            let op = if self.cursor.eat("+").is_some() {
                BinOp::Add
            } else if self.cursor.eat("-").is_some() {
                BinOp::Sub
            } else {
                break;
            };
            let right = self.product(depth.saturating_add(1), parens)?;
            left = binary(op, left, right);
        }
        Ok(left)
    }

    fn product(&mut self, depth: usize, parens: usize) -> Result<Expr, ()> {
        let mut left = self.unary(depth, parens)?;
        loop {
            let op = if self.cursor.eat("*").is_some() {
                BinOp::Mul
            } else if self.cursor.eat("/").is_some() {
                BinOp::Div
            } else if self.cursor.eat("%").is_some() {
                BinOp::Rem
            } else {
                break;
            };
            let right = self.unary(depth.saturating_add(1), parens)?;
            left = binary(op, left, right);
        }
        Ok(left)
    }

    fn unary(&mut self, depth: usize, parens: usize) -> Result<Expr, ()> {
        self.guard(depth, parens)?;
        if self.cursor.eat("!").is_some() {
            let value = self.unary(depth.saturating_add(1), parens)?;
            let span = value.span;
            return Ok(Expr {
                node: ExprNode::Not(Box::new(value)),
                span,
            });
        }
        if self.cursor.eat("-").is_some() {
            let value = self.unary(depth.saturating_add(1), parens)?;
            let span = value.span;
            return Ok(Expr {
                node: ExprNode::Neg(Box::new(value)),
                span,
            });
        }
        self.postfix(depth, parens)
    }

    fn postfix(&mut self, depth: usize, parens: usize) -> Result<Expr, ()> {
        let mut value = self.primary(depth, parens)?;
        loop {
            if self.cursor.eat(".").is_some() {
                let name = self.cursor.expect_name()?;
                if self.cursor.eat("(").is_some() {
                    let op = macro_op(&name.text).ok_or_else(|| {
                        self.cursor
                            .findings
                            .push(syntax(name.span, "unknown macro"));
                    })?;
                    let bind = self.cursor.expect_name()?;
                    self.cursor.expect(",")?;
                    let body = self.expr(depth.saturating_add(1), parens)?;
                    self.cursor.expect(")")?;
                    let span = value.span;
                    value = Expr {
                        node: ExprNode::Macro {
                            on: Box::new(value),
                            op,
                            bind,
                            body: Box::new(body),
                        },
                        span,
                    };
                } else {
                    let span = value.span;
                    value = Expr {
                        node: ExprNode::Select(Box::new(value), name),
                        span,
                    };
                }
            } else if self.cursor.eat("[").is_some() {
                let index = self.expr(depth.saturating_add(1), parens)?;
                self.cursor.expect("]")?;
                let span = value.span;
                value = Expr {
                    node: ExprNode::Index(Box::new(value), Box::new(index)),
                    span,
                };
            } else {
                break;
            }
        }
        Ok(value)
    }

    fn primary(&mut self, depth: usize, parens: usize) -> Result<Expr, ()> {
        self.guard(depth, parens)?;
        let token = self.cursor.bump().ok_or_else(|| {
            self.cursor
                .findings
                .push(syntax(self.cursor.span(), "expected expression"));
        })?;
        let span = token.span;
        let text = token.text.clone();
        let kind = token.kind;
        let simple =
            match (kind, text.as_str()) {
                (TokenKind::Number, _) => parse_u64(&text)
                    .map(|value| ExprNode::Int(value))
                    .map_err(|_| {
                        self.cursor
                            .findings
                            .push(syntax(span, "integer is out of range"));
                    })?,
                (TokenKind::Decimal, _) => ExprNode::Decimal(text.clone()),
                (TokenKind::Text, _) => ExprNode::Text(text.clone()),
                (TokenKind::Name, "true") => ExprNode::Bool(true),
                (TokenKind::Name, "false") => ExprNode::Bool(false),
                (TokenKind::Name, "null") => ExprNode::Null,
                (TokenKind::Name, "unit") => ExprNode::Unit,
                (TokenKind::TypeName, _) => {
                    let name = Name {
                        text: text.strip_prefix('#').unwrap_or(&text).to_owned(),
                        span,
                    };
                    ExprNode::TypeArg(name)
                }
                (TokenKind::Name, _) => return self.named(text, span, depth, parens),
                (TokenKind::Symbol, "(") => {
                    let value = self.expr(depth.saturating_add(1), parens.saturating_add(1))?;
                    self.cursor.expect(")")?;
                    return Ok(value);
                }
                (TokenKind::Symbol, "[") => return self.list(span, depth, parens),
                (TokenKind::Symbol, "{") => return self.record(span, depth, parens),
                _ => {
                    self.cursor
                        .findings
                        .push(syntax(span, "invalid primary expression"));
                    return Err(());
                }
            };
        Ok(Expr { node: simple, span })
    }

    fn named(&mut self, text: String, span: Span, depth: usize, parens: usize) -> Result<Expr, ()> {
        if self.cursor.eat("(").is_some() {
            return match text.as_str() {
                "let" => self.let_expr(span, depth, parens),
                "fold" | "foldl" => self.fold_expr(text == "foldl", span, depth, parens),
                "case" => self.case_expr(span, depth, parens),
                _ => self.call_expr(text, span, depth, parens),
            };
        }
        Ok(Expr {
            node: ExprNode::Name(text),
            span,
        })
    }

    fn let_expr(&mut self, span: Span, depth: usize, parens: usize) -> Result<Expr, ()> {
        let bind = self.cursor.expect_name()?;
        self.cursor.expect(",")?;
        let value = self.expr(depth.saturating_add(1), parens)?;
        self.cursor.expect(",")?;
        let body = self.expr(depth.saturating_add(1), parens)?;
        self.cursor.expect(")")?;
        Ok(Expr {
            node: ExprNode::Let {
                bind,
                value: Box::new(value),
                body: Box::new(body),
            },
            span,
        })
    }

    fn fold_expr(
        &mut self,
        left: bool,
        span: Span,
        depth: usize,
        parens: usize,
    ) -> Result<Expr, ()> {
        let list = self.expr(depth.saturating_add(1), parens)?;
        self.cursor.expect(",")?;
        let seed = self.expr(depth.saturating_add(1), parens)?;
        self.cursor.expect(",")?;
        let acc = self.cursor.expect_name()?;
        self.cursor.expect(",")?;
        let item = self.cursor.expect_name()?;
        self.cursor.expect(",")?;
        let body = self.expr(depth.saturating_add(1), parens)?;
        self.cursor.expect(")")?;
        Ok(Expr {
            node: ExprNode::Fold {
                left,
                list: Box::new(list),
                seed: Box::new(seed),
                acc,
                item,
                body: Box::new(body),
            },
            span,
        })
    }

    fn case_expr(&mut self, span: Span, depth: usize, parens: usize) -> Result<Expr, ()> {
        let subject = self.expr(depth.saturating_add(1), parens)?;
        self.cursor.expect(",")?;
        let mut arms = Vec::new();
        loop {
            arms.push(self.arm(depth.saturating_add(1), parens)?);
            if arms.len() > 64 {
                self.cursor
                    .findings
                    .push(size(span, "case has at most 64 arms"));
                return Err(());
            }
            if self.cursor.eat(",").is_none() {
                break;
            }
        }
        self.cursor.expect(")")?;
        Ok(Expr {
            node: ExprNode::Case {
                subject: Box::new(subject),
                arms,
            },
            span,
        })
    }

    fn arm(&mut self, depth: usize, parens: usize) -> Result<Arm, ()> {
        let token = self.cursor.bump().ok_or_else(|| {
            self.cursor
                .findings
                .push(syntax(self.cursor.span(), "expected case arm"));
        })?;
        let pattern = if token.kind == TokenKind::Text {
            CasePattern::Text(token.text.clone(), token.span)
        } else if token.kind == TokenKind::Name {
            let name = Name {
                text: token.text.clone(),
                span: token.span,
            };
            let bind = if self.cursor.eat("(").is_some() {
                let bind = self.cursor.expect_name()?;
                self.cursor.expect(")")?;
                Some(bind)
            } else {
                None
            };
            CasePattern::Alternative { name, bind }
        } else {
            self.cursor
                .findings
                .push(syntax(token.span, "invalid case pattern"));
            return Err(());
        };
        self.cursor.expect(":")?;
        let value = self.expr(depth, parens)?;
        Ok(Arm { pattern, value })
    }

    fn call_expr(
        &mut self,
        text: String,
        span: Span,
        depth: usize,
        parens: usize,
    ) -> Result<Expr, ()> {
        let name = Name { text, span };
        let mut args = Vec::new();
        if self.cursor.eat(")").is_none() {
            loop {
                args.push(self.expr(depth.saturating_add(1), parens)?);
                if self.cursor.eat(",").is_none() {
                    break;
                }
            }
            self.cursor.expect(")")?;
        }
        Ok(Expr {
            node: ExprNode::Call { name, args },
            span,
        })
    }

    fn list(&mut self, span: Span, depth: usize, parens: usize) -> Result<Expr, ()> {
        let mut values = Vec::new();
        if self.cursor.eat("]").is_none() {
            loop {
                values.push(self.expr(depth.saturating_add(1), parens)?);
                if self.cursor.eat(",").is_none() {
                    break;
                }
            }
            self.cursor.expect("]")?;
        }
        Ok(Expr {
            node: ExprNode::List(values),
            span,
        })
    }

    fn record(&mut self, span: Span, depth: usize, parens: usize) -> Result<Expr, ()> {
        let mut values = Vec::new();
        if self.cursor.eat("}").is_none() {
            loop {
                values.push(binding(self.cursor, depth, parens)?);
                if self.cursor.eat(",").is_none() {
                    break;
                }
            }
            self.cursor.expect("}")?;
        }
        if values.len() > 64 {
            self.cursor
                .findings
                .push(size(span, "record has at most 64 fields"));
            return Err(());
        }
        Ok(Expr {
            node: ExprNode::Record(values),
            span,
        })
    }
}

pub(crate) fn binding(cursor: &mut Cursor<'_>, depth: usize, parens: usize) -> Result<Binding, ()> {
    let name = cursor.expect_name()?;
    cursor.expect("=")?;
    let mut parser = ExprParser::new(cursor);
    parser.tokens = depth.min(MAX_TOKENS);
    let value = parser.expr(depth, parens)?;
    Ok(Binding { name, value })
}

pub(crate) fn binary(op: BinOp, left: Expr, right: Expr) -> Expr {
    let span = left.span;
    Expr {
        node: ExprNode::Binary(op, Box::new(left), Box::new(right)),
        span,
    }
}

pub(crate) fn rel_op(text: Option<&str>) -> Option<RelOp> {
    match text? {
        "==" => Some(RelOp::Eq),
        "!=" => Some(RelOp::Ne),
        "<=" => Some(RelOp::Le),
        ">=" => Some(RelOp::Ge),
        "<" => Some(RelOp::Lt),
        ">" => Some(RelOp::Gt),
        _ => None,
    }
}

fn macro_op(text: &str) -> Option<MacroOp> {
    Some(match text {
        "all" => MacroOp::All,
        "count" => MacroOp::Count,
        "distinct_by" => MacroOp::DistinctBy,
        "exists" => MacroOp::Exists,
        "exists_one" => MacroOp::ExistsOne,
        "filter" => MacroOp::Filter,
        "flat_map" => MacroOp::FlatMap,
        "group_by" => MacroOp::GroupBy,
        "map" => MacroOp::Map,
        "max_by" => MacroOp::MaxBy,
        "min_by" => MacroOp::MinBy,
        "sort_by" => MacroOp::SortBy,
        "sort_desc_by" => MacroOp::SortDescBy,
        _ => return None,
    })
}

pub(crate) fn parse_u64(text: &str) -> Result<u64, ()> {
    text.parse::<u64>().map_err(|_| ())
}

pub(crate) fn parse(text: &str) -> Phase<Expr> {
    let tokens = Lexer::new(text).lex()?;
    if tokens.len() > MAX_TOKENS {
        return Err(vec![size(
            tokens.first().map_or(Span::default(), |token| token.span),
            "expression has at most 128 tokens",
        )]);
    }
    let mut cursor = Cursor::new(&tokens);
    let value = ExprParser::new(&mut cursor).parse();
    if value.is_ok() {
        let _ = cursor.finish();
    }
    match value {
        Ok(value) => cursor.result(value),
        Err(()) => Err(cursor.findings),
    }
}

pub(crate) fn parse_errors(text: &str) -> Phase<crate::ast::Errors> {
    let tokens = Lexer::new(text).lex()?;
    let mut cursor = Cursor::new(&tokens);
    let parsed = parse_error_list(&mut cursor);
    if parsed.is_ok() {
        let _ = cursor.finish();
    }
    match parsed {
        Ok(errors) => cursor.result(errors),
        Err(()) => Err(cursor.findings),
    }
}

fn parse_error_list(cursor: &mut Cursor<'_>) -> Result<crate::ast::Errors, ()> {
    cursor.expect("[")?;
    if cursor.eat("*").is_some() {
        cursor.expect("]")?;
        return Ok(crate::ast::Errors::All);
    }
    let mut codes = Vec::new();
    if cursor.peek_is("]") {
        let span = cursor.span();
        cursor
            .findings
            .push(syntax(span, "error list has at least one code"));
        return Err(());
    }
    loop {
        let token = cursor.bump().ok_or_else(|| {
            let span = cursor.span();
            cursor.findings.push(syntax(span, "expected error code"));
        })?;
        let code = match token.kind {
            TokenKind::Word => crate::ast::ErrorCode::Named(Name {
                text: token.text.clone(),
                span: token.span,
            }),
            TokenKind::Number if token.text.len() == 3 => {
                let status = parse_status(token).map_err(|_| {
                    cursor
                        .findings
                        .push(syntax(token.span, "invalid HTTP status"));
                })?;
                if cursor.eat("..").is_some() {
                    let end_token = cursor.bump().ok_or_else(|| {
                        let span = cursor.span();
                        cursor.findings.push(syntax(span, "expected status"));
                    })?;
                    if end_token.kind != TokenKind::Number || end_token.text.len() != 3 {
                        cursor
                            .findings
                            .push(syntax(end_token.span, "invalid HTTP status"));
                        return Err(());
                    }
                    let end = parse_status(end_token).map_err(|_| {
                        cursor
                            .findings
                            .push(syntax(end_token.span, "invalid HTTP status"));
                    })?;
                    if end < status {
                        cursor
                            .findings
                            .push(syntax(end_token.span, "status range is ascending"));
                        return Err(());
                    }
                    crate::ast::ErrorCode::StatusRange(status, end, token.span)
                } else {
                    crate::ast::ErrorCode::Status(status, token.span)
                }
            }
            _ => {
                cursor
                    .findings
                    .push(syntax(token.span, "invalid error code"));
                return Err(());
            }
        };
        codes.push(code);
        if codes.len() > 64 {
            cursor
                .findings
                .push(size(token.span, "error list has at most 64 codes"));
            return Err(());
        }
        if cursor.eat(",").is_none() {
            break;
        }
    }
    cursor.expect("]")?;
    Ok(crate::ast::Errors::Listed(codes))
}

fn parse_status(token: &super::lexer::Token) -> Result<u16, ()> {
    token
        .text
        .parse::<u16>()
        .ok()
        .filter(|status| (100..=599).contains(status))
        .ok_or(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_precedence_calls_collections_and_macros() {
        for text in [
            "a+b*c>=2&&ok?{x=[1,2],y=null}:false",
            "let(x,1,x+2)",
            "fold([1,2],0,acc,item,acc+item)",
            "case(in.value,\"none\":0,ok(v):v)",
            "rows.map(row,row.value)",
            "parse_json(text,#input)",
        ] {
            assert!(parse(text).is_ok(), "refused {text}");
        }
    }

    #[test]
    fn refuses_malformed_and_oversized_expressions() {
        for text in ["", "a<b<c", "[1,]", "{x=1,}", "let(x,1)", "case(x)"] {
            assert!(parse(text).is_err(), "accepted {text}");
        }
        let oversized = "1+".repeat(100) + "1";
        assert!(parse(&oversized).is_err());
    }

    #[test]
    fn parses_error_lists_and_refuses_invalid_statuses() {
        assert!(matches!(parse_errors("[*]"), Ok(crate::ast::Errors::All)));
        assert!(matches!(
            parse_errors("[BadInput,400,500..599]"),
            Ok(crate::ast::Errors::Listed(codes)) if codes.len() == 3
        ));
        for text in ["[]", "[400,]", "[99]", "[600]", "[500..400]", "[400..x]"] {
            assert!(parse_errors(text).is_err(), "accepted {text}");
        }
    }

    #[test]
    fn split_check_follows_the_claim_polarity() {
        let and = parse("a&&b").expect("valid expression");
        let or = parse("a||b").expect("valid expression");
        assert!(!split_check(&and, false).is_empty());
        assert!(split_check(&and, true).is_empty());
        assert!(split_check(&or, false).is_empty());
        assert!(!split_check(&or, true).is_empty());
    }
}

pub(crate) fn split_check(expr: &Expr, never: bool) -> Vec<crate::diag::Finding> {
    let mut expr = expr;
    while let ExprNode::Let { body, .. } = &expr.node {
        expr = body;
    }
    let split = match &expr.node {
        ExprNode::Binary(BinOp::And, _, _) => !never,
        ExprNode::Binary(BinOp::Or, _, _) => never,
        ExprNode::If(_, _, _) => true,
        _ => false,
    };
    if split {
        vec![finding(
            Code::Split,
            expr.span,
            "cond",
            "one claim on each line",
            "one claim",
        )]
    } else {
        Vec::new()
    }
}
