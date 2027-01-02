//! A small strict S-expression reader for Z3's model output.

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Node {
    Atom(String),
    List(Vec<Node>),
}

impl Node {
    pub(crate) fn atom(&self) -> Result<&str, ()> {
        match self {
            Self::Atom(value) => Ok(value),
            Self::List(_) => Err(()),
        }
    }

    pub(crate) fn list(&self) -> Result<&[Node], ()> {
        match self {
            Self::List(values) => Ok(values),
            Self::Atom(_) => Err(()),
        }
    }
}

pub(crate) fn parse(input: &str) -> Result<Vec<Node>, ()> {
    let (nodes, rest) = nodes(input.as_bytes())?;
    if rest.iter().all(u8::is_ascii_whitespace) {
        Ok(nodes)
    } else {
        Err(())
    }
}

fn nodes(mut input: &[u8]) -> Result<(Vec<Node>, &[u8]), ()> {
    let mut result = Vec::new();
    loop {
        input = whitespace(input);
        if input.is_empty() || input.first() == Some(&b')') {
            return Ok((result, input));
        }
        let (node, rest) = node(input)?;
        result.push(node);
        input = rest;
    }
}

fn whitespace(mut input: &[u8]) -> &[u8] {
    while input.first().is_some_and(u8::is_ascii_whitespace) {
        input = input.split_first().map_or(input, |(_, rest)| rest);
    }
    input
}

fn node(input: &[u8]) -> Result<(Node, &[u8]), ()> {
    let input = whitespace(input);
    match input.first() {
        Some(b'(') => list(input),
        Some(b')') | None => Err(()),
        Some(_) => atom(input),
    }
}

fn atom(input: &[u8]) -> Result<(Node, &[u8]), ()> {
    let length = input
        .iter()
        .position(|byte| byte.is_ascii_whitespace() || matches!(byte, b'(' | b')'))
        .unwrap_or(input.len());
    if length == 0 || !input.iter().all(u8::is_ascii) {
        return Err(());
    }
    let (head, rest) = input.split_at(length);
    let value = std::str::from_utf8(head).map_err(|_| ())?.to_owned();
    Ok((Node::Atom(value), rest))
}

fn list(input: &[u8]) -> Result<(Node, &[u8]), ()> {
    let input = input.split_first().ok_or(())?.1;
    let (values, rest) = nodes(input)?;
    let rest = rest.split_first().ok_or(())?;
    if rest.0 != &b')' {
        return Err(());
    }
    Ok((Node::List(values), rest.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_nested_values_and_rejects_garbage() {
        let parsed = match parse("((x (- 1)) (y 2)) true") {
            Ok(values) => values,
            Err(()) => std::process::abort(),
        };
        assert_eq!(parsed.len(), 2);
        assert_eq!(parse("(x"), Err(()));
        assert_eq!(parse("x)"), Err(()));
        assert_eq!(
            parse("(x) ()"),
            Ok(vec![
                Node::List(vec![Node::Atom("x".to_owned())]),
                Node::List(Vec::new()),
            ])
        );
    }
}
