use crate::ast::{
    Alternative, BoundValue, Kind, Member, Name, Presence, RelOp, Scalar, SizedInt, Span, Type,
    TypeNode,
};
use crate::diag::Phase;

use super::expr::rel_op;
use super::lexer::{Cursor, Lexer, Token, TokenKind, add, size, syntax};

const MAX_DEPTH: usize = 16;
const MAX_MEMBERS: usize = 64;

pub(crate) fn parse(text: &str) -> Phase<Type> {
    let tokens = match Lexer::new(text).lex() {
        Ok(tokens) => tokens,
        Err(findings) => return Err(findings),
    };
    let mut cursor = Cursor::new(&tokens);
    let result = parse_from(&mut cursor, 0);
    if result.is_ok() {
        let _ = cursor.finish();
    }
    match result {
        Ok(ty) => cursor.result(ty),
        Err(()) => {
            super::lexer::sorted(&mut cursor.findings);
            Err(cursor.findings)
        }
    }
}

pub(crate) fn parse_from(cursor: &mut Cursor<'_>, depth: usize) -> Result<Type, ()> {
    guard(cursor, depth)?;
    let span = cursor.span();
    let mut alternatives = Vec::new();
    loop {
        let default = cursor.eat("*").is_some();
        let ty = meet(cursor, depth)?;
        alternatives.push(Alternative { default, ty });
        if cursor.eat("|").is_none() {
            break;
        }
    }
    if alternatives.len() == 1 && !alternatives.first().is_some_and(|alt| alt.default) {
        return alternatives.pop().map(|alt| alt.ty).ok_or(());
    }
    Ok(Type {
        node: TypeNode::Join(alternatives),
        span,
    })
}

fn meet(cursor: &mut Cursor<'_>, depth: usize) -> Result<Type, ()> {
    let span = cursor.span();
    let mut terms = vec![term(cursor, depth)?];
    while cursor.eat("&").is_some() {
        terms.push(term(cursor, depth)?);
    }
    if terms.len() == 1 {
        return terms.pop().ok_or(());
    }
    Ok(Type {
        node: TypeNode::Meet(terms),
        span,
    })
}

fn term(cursor: &mut Cursor<'_>, depth: usize) -> Result<Type, ()> {
    guard(cursor, depth)?;
    let span = cursor.span();
    if cursor.eat("_|").is_some() {
        cursor.expect("_")?;
        return Ok(typed(TypeNode::Bottom, span));
    }
    if cursor.eat("_").is_some() {
        return Ok(typed(TypeNode::Top, span));
    }
    if cursor.eat("(").is_some() {
        let ty = parse_from(cursor, depth.saturating_add(1))?;
        cursor.expect(")")?;
        return Ok(ty);
    }
    if cursor.eat("[~").is_some() {
        return Err(());
    }
    if cursor.peek_is("[") {
        return bracket(cursor, span, depth);
    }
    if cursor.peek_is("{") {
        return brace(cursor, span, depth);
    }
    if cursor.peek_is("=~") || cursor.peek_is("!~") {
        let negated = cursor.eat("!~").is_some();
        if !negated {
            cursor.expect("=~")?;
        }
        let text = take_text(cursor)?;
        return Ok(typed(TypeNode::Pattern { negated, text }, span));
    }
    if let Some(op) = rel_op(cursor.peek().map(|token| token.text.as_str())) {
        cursor.bump();
        if cursor.peek_is("len") {
            return Err(());
        }
        let value = bound_value(cursor)?;
        return Ok(typed(TypeNode::Bound(op, value), span));
    }

    let token = cursor.bump().ok_or_else(|| {
        let span = cursor.span();
        add(&mut cursor.findings, syntax(span, "expected type"));
    })?;
    let text = token.text.clone();
    match token.kind {
        TokenKind::Number | TokenKind::Decimal | TokenKind::Text => {
            let scalar = scalar_token(token, false)?;
            Ok(typed(TypeNode::Literal(scalar), span))
        }
        TokenKind::Symbol if text == "-" => {
            let value = cursor.bump().ok_or_else(|| {
                let span = cursor.span();
                add(
                    &mut cursor.findings,
                    syntax(span, "expected signed literal"),
                );
            })?;
            if !matches!(value.kind, TokenKind::Number | TokenKind::Decimal) {
                add(
                    &mut cursor.findings,
                    syntax(value.span, "expected signed number"),
                );
                return Err(());
            }
            let scalar = scalar_token(value, true)?;
            Ok(typed(TypeNode::Literal(scalar), span))
        }
        TokenKind::Name => named_term(cursor, token, span, depth),
        TokenKind::TypeName => Ok(typed(
            TypeNode::Named(Name {
                text: text.strip_prefix('#').unwrap_or(&text).to_owned(),
                span,
            }),
            span,
        )),
        _ => {
            add(&mut cursor.findings, syntax(span, "invalid type term"));
            Err(())
        }
    }
}

fn named_term(
    cursor: &mut Cursor<'_>,
    token: &Token,
    span: Span,
    depth: usize,
) -> Result<Type, ()> {
    let text = token.text.as_str();
    if text == "len" {
        let op = take_rel(cursor)?;
        let value = take_unsigned(cursor)?;
        return Ok(typed(TypeNode::Len(op, value), span));
    }
    if matches!(text, "true" | "false") {
        return Ok(typed(TypeNode::Literal(Scalar::Bool(text == "true")), span));
    }
    if let Some(kind) = kind(text) {
        return Ok(typed(TypeNode::Kind(kind), span));
    }
    if let Some(sized) = sized_int(text) {
        return Ok(typed(TypeNode::Sized(sized), span));
    }
    if matches!(text, "option" | "result" | "variant") && cursor.eat("(").is_some() {
        return composite(cursor, text, span, depth);
    }
    add(&mut cursor.findings, syntax(span, "unknown type term"));
    Err(())
}

fn composite(cursor: &mut Cursor<'_>, name: &str, span: Span, depth: usize) -> Result<Type, ()> {
    let next = depth.saturating_add(1);
    let node = match name {
        "option" => {
            let inner = parse_from(cursor, next)?;
            cursor.expect(")")?;
            TypeNode::Option(Box::new(inner))
        }
        "result" => {
            let ok = parse_from(cursor, next)?;
            cursor.expect(",")?;
            let err = parse_from(cursor, next)?;
            cursor.expect(")")?;
            TypeNode::Result(Box::new(ok), Box::new(err))
        }
        "variant" => {
            let mut variants = Vec::new();
            loop {
                let name = cursor.expect_name()?;
                cursor.expect(":")?;
                let ty = parse_from(cursor, next)?;
                variants.push((name, ty));
                if variants.len() > MAX_MEMBERS {
                    add(
                        &mut cursor.findings,
                        size(span, "variant has at most 64 alternatives"),
                    );
                    return Err(());
                }
                if cursor.eat(",").is_none() {
                    break;
                }
            }
            cursor.expect(")")?;
            TypeNode::Variant(variants)
        }
        _ => return Err(()),
    };
    Ok(typed(node, span))
}

fn bracket(cursor: &mut Cursor<'_>, span: Span, depth: usize) -> Result<Type, ()> {
    cursor.expect("[")?;
    if cursor.eat("...").is_some() {
        let inner = parse_from(cursor, depth.saturating_add(1))?;
        cursor.expect("]")?;
        return Ok(typed(TypeNode::List(Box::new(inner)), span));
    }
    let mut members = Vec::new();
    loop {
        members.push(parse_from(cursor, depth.saturating_add(1))?);
        if members.len() > MAX_MEMBERS {
            add(
                &mut cursor.findings,
                size(span, "tuple has at most 64 members"),
            );
            return Err(());
        }
        if cursor.eat(",").is_none() {
            break;
        }
    }
    cursor.expect("]")?;
    Ok(typed(TypeNode::Tuple(members), span))
}

fn brace(cursor: &mut Cursor<'_>, span: Span, depth: usize) -> Result<Type, ()> {
    cursor.expect("{")?;
    if cursor.eat("[").is_some() {
        let key = parse_from(cursor, depth.saturating_add(1))?;
        cursor.expect("]")?;
        cursor.expect(":")?;
        let value = parse_from(cursor, depth.saturating_add(1))?;
        cursor.expect("}")?;
        return Ok(typed(TypeNode::Dict(Box::new(key), Box::new(value)), span));
    }
    let mut members = Vec::new();
    let mut open = false;
    if cursor.eat("...").is_some() {
        open = true;
        cursor.expect("}")?;
        return Ok(typed(TypeNode::Record { members, open }, span));
    }
    if !cursor.peek_is("}") {
        loop {
            members.push(member(cursor, depth.saturating_add(1))?);
            if members.len() > MAX_MEMBERS {
                add(
                    &mut cursor.findings,
                    size(span, "record has at most 64 fields"),
                );
                return Err(());
            }
            if cursor.eat(",").is_none() {
                break;
            }
            if cursor.eat("...").is_some() {
                open = true;
                break;
            }
        }
    }
    cursor.expect("}")?;
    Ok(typed(TypeNode::Record { members, open }, span))
}

fn member(cursor: &mut Cursor<'_>, depth: usize) -> Result<Member, ()> {
    if cursor.peek_kind(TokenKind::TypeName) {
        let name = cursor.expect_type_name()?;
        cursor.expect("...")?;
        return Ok(Member::Embed(name));
    }
    let name = cursor.expect_name()?;
    let presence = if cursor.eat("?").is_some() {
        Presence::Optional
    } else if cursor.eat("!").is_some() {
        Presence::Supplied
    } else {
        Presence::Plain
    };
    let wire = if cursor.eat("@").is_some() {
        Some(take_text(cursor)?)
    } else {
        None
    };
    cursor.expect(":")?;
    let ty = parse_from(cursor, depth)?;
    Ok(Member::Field {
        name,
        presence,
        wire,
        ty,
    })
}

fn bound_value(cursor: &mut Cursor<'_>) -> Result<BoundValue, ()> {
    if cursor.peek_kind(TokenKind::Name) && !cursor.peek_is("true") && !cursor.peek_is("false") {
        return cursor.expect_name().map(BoundValue::Sibling);
    }
    let negative = cursor.eat("-").is_some();
    let token = cursor.bump().ok_or_else(|| {
        let span = cursor.span();
        add(&mut cursor.findings, syntax(span, "expected bound value"));
    })?;
    scalar_token(token, negative)
        .map(BoundValue::Scalar)
        .map_err(|_| {
            add(
                &mut cursor.findings,
                syntax(token.span, "invalid bound value"),
            );
        })
}

fn scalar_token(token: &Token, negative: bool) -> Result<Scalar, ()> {
    match token.kind {
        TokenKind::Text if !negative => Ok(Scalar::Text(token.text.clone())),
        TokenKind::Decimal => {
            if negative {
                Ok(Scalar::Decimal(format!("-{}", token.text)))
            } else {
                Ok(Scalar::Decimal(token.text.clone()))
            }
        }
        TokenKind::Number => {
            let magnitude = super::expr::parse_u64(&token.text)?;
            if negative {
                let min_magnitude = (i64::MAX as u64).saturating_add(1);
                if magnitude == min_magnitude {
                    Ok(Scalar::Int(i64::MIN))
                } else {
                    let value = i64::try_from(magnitude).map_err(|_| ())?;
                    value.checked_neg().map(Scalar::Int).ok_or(())
                }
            } else {
                i64::try_from(magnitude).map(Scalar::Int).map_err(|_| ())
            }
        }
        _ => Err(()),
    }
}

fn take_text(cursor: &mut Cursor<'_>) -> Result<String, ()> {
    let token = cursor.bump().ok_or_else(|| {
        let span = cursor.span();
        add(&mut cursor.findings, syntax(span, "expected text"));
    })?;
    if token.kind == TokenKind::Text {
        Ok(token.text.clone())
    } else {
        add(&mut cursor.findings, syntax(token.span, "expected text"));
        Err(())
    }
}

fn take_unsigned(cursor: &mut Cursor<'_>) -> Result<u64, ()> {
    let token = cursor.bump().ok_or_else(|| {
        let span = cursor.span();
        add(
            &mut cursor.findings,
            syntax(span, "expected unsigned integer"),
        );
    })?;
    if token.kind != TokenKind::Number {
        add(
            &mut cursor.findings,
            syntax(token.span, "expected unsigned integer"),
        );
        return Err(());
    }
    super::expr::parse_u64(&token.text).map_err(|_| {
        add(
            &mut cursor.findings,
            syntax(token.span, "integer is out of range"),
        );
    })
}

fn take_rel(cursor: &mut Cursor<'_>) -> Result<RelOp, ()> {
    let span = cursor.span();
    let op = rel_op(cursor.peek().map(|token| token.text.as_str())).ok_or_else(|| {
        add(&mut cursor.findings, syntax(span, "expected relation"));
    })?;
    cursor.bump();
    Ok(op)
}

fn guard(cursor: &mut Cursor<'_>, depth: usize) -> Result<(), ()> {
    if depth > MAX_DEPTH {
        let span = cursor.span();
        add(
            &mut cursor.findings,
            size(span, "type nesting is at most 16"),
        );
        Err(())
    } else {
        Ok(())
    }
}

fn typed(node: TypeNode, span: Span) -> Type {
    Type { node, span }
}

fn kind(text: &str) -> Option<Kind> {
    Some(match text {
        "bool" => Kind::Bool,
        "int" => Kind::Int,
        "float" => Kind::Float,
        "string" => Kind::String,
        "bytes" => Kind::Bytes,
        "instant" => Kind::Instant,
        "null" => Kind::Null,
        "unit" => Kind::Unit,
        _ => return None,
    })
}

fn sized_int(text: &str) -> Option<SizedInt> {
    Some(match text {
        "int8" => SizedInt::Int8,
        "int16" => SizedInt::Int16,
        "rune" | "int32" => SizedInt::Int32,
        "int64" => SizedInt::Int64,
        "uint8" => SizedInt::Uint8,
        "uint16" => SizedInt::Uint16,
        "uint32" => SizedInt::Uint32,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_composite_types_and_signed_literals() -> Result<(), ()> {
        let ty = parse(
            "{id:string&len<=40,note?:string,#base...,values:[...int&>=0],pair:[int,string],maybe:option(int),out:result(int,string),kind:variant(circle:#shape,square:#shape),...}",
        );
        assert!(ty.is_ok());
        assert!(matches!(
            parse("-9223372036854775808").map(|ty| ty.node),
            Ok(TypeNode::Literal(Scalar::Int(i64::MIN)))
        ));
        assert!(parse("{=[string]:int}").is_err());
        Ok(())
    }

    #[test]
    fn accepts_defaults_bounds_patterns_and_open_records() -> Result<(), ()> {
        assert!(matches!(
            parse("*8080|int&>=1&<=65535").map(|ty| ty.node),
            Ok(TypeNode::Join(_))
        ));
        assert!(parse("{a:int,...}").is_ok());
        assert!(parse("{...}").is_ok());
        assert!(parse("string&=~\"[a-z]+\"&!~\"x\"").is_ok());
        assert!(parse("int&>=lo_seconds").is_ok());
        Ok(())
    }

    #[test]
    fn refuses_malformed_and_excessively_nested_types() -> Result<(), ()> {
        for text in [
            "",
            "[]",
            "option()",
            "variant()",
            "{a:int,}",
            "01",
            "1s",
            "#",
        ] {
            assert!(parse(text).is_err(), "accepted {text}");
        }
        let nested = "option(".repeat(17) + &"int".to_owned() + &")".repeat(17);
        assert!(parse(&nested).is_err());
        Ok(())
    }
}
