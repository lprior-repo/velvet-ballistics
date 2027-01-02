use crate::{Budget, Refusal};

pub(crate) const MAX_BYTES: usize = 16 * 1_048_576;
const MAX_NODES: usize = 1_048_576;
const MAX_LIST: usize = 65_536;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum SExpr {
    Atom(String),
    String(Vec<u8>),
    List(Vec<SExpr>),
}

impl Drop for SExpr {
    fn drop(&mut self) {
        let mut pending = Vec::new();
        if let Self::List(items) = self {
            pending.append(items);
        }
        while let Some(mut value) = pending.pop() {
            if let Self::List(items) = &mut value {
                pending.append(items);
            }
        }
    }
}

impl SExpr {
    pub(crate) fn atom(&self) -> Result<&str, Refusal> {
        match self {
            Self::Atom(text) => Ok(text),
            _ => Err(Refusal::Syntax),
        }
    }

    pub(crate) fn string(&self) -> Result<&[u8], Refusal> {
        match self {
            Self::String(bytes) => Ok(bytes),
            _ => Err(Refusal::Syntax),
        }
    }

    pub(crate) fn list(&self) -> Result<&[SExpr], Refusal> {
        match self {
            Self::List(items) => Ok(items),
            _ => Err(Refusal::Syntax),
        }
    }

    pub(crate) fn is_atom(&self, expected: &str) -> bool {
        matches!(self, Self::Atom(text) if text == expected)
    }
}

struct Frame {
    items: Vec<SExpr>,
}

pub(crate) fn read_all(
    bytes: &[u8],
    max_depth: usize,
    budget: &mut Budget,
) -> Result<Vec<SExpr>, Refusal> {
    if bytes.len() > MAX_BYTES || !bytes.is_ascii() {
        return Err(Refusal::TooLarge);
    }
    let mut stack = Vec::new();
    let mut roots = Vec::new();
    let mut nodes = 0usize;
    let mut pos = 0usize;
    while let Some(&byte) = bytes.get(pos) {
        budget.tick()?;
        if byte.is_ascii_whitespace() {
            pos = pos.checked_add(1).ok_or(Refusal::TooLarge)?;
            continue;
        }
        let (value, next) = match byte {
            b'(' => {
                if stack.len() >= max_depth {
                    return Err(Refusal::TooLarge);
                }
                stack.push(Frame { items: Vec::new() });
                pos = pos.checked_add(1).ok_or(Refusal::TooLarge)?;
                continue;
            }
            b')' => {
                let frame = stack.pop().ok_or(Refusal::Syntax)?;
                if frame.items.len() > MAX_LIST {
                    return Err(Refusal::TooLarge);
                }
                nodes = nodes.checked_add(1).ok_or(Refusal::TooLarge)?;
                if nodes > MAX_NODES {
                    return Err(Refusal::TooLarge);
                }
                (
                    SExpr::List(frame.items),
                    pos.checked_add(1).ok_or(Refusal::TooLarge)?,
                )
            }
            b'"' => {
                let (value, next) = read_string(bytes, pos, budget)?;
                nodes = nodes.checked_add(1).ok_or(Refusal::TooLarge)?;
                if nodes > MAX_NODES {
                    return Err(Refusal::TooLarge);
                }
                (value, next.checked_add(1).ok_or(Refusal::TooLarge)?)
            }
            _ => {
                let start = pos;
                while let Some(&current) = bytes.get(pos) {
                    if current.is_ascii_whitespace() || matches!(current, b'(' | b')' | b'"') {
                        break;
                    }
                    if !current.is_ascii() || current.is_ascii_control() {
                        return Err(Refusal::Syntax);
                    }
                    pos = pos.checked_add(1).ok_or(Refusal::TooLarge)?;
                }
                if pos == start {
                    return Err(Refusal::Syntax);
                }
                let text = std::str::from_utf8(bytes.get(start..pos).ok_or(Refusal::Syntax)?)
                    .map_err(|_| Refusal::Syntax)?;
                nodes = nodes.checked_add(1).ok_or(Refusal::TooLarge)?;
                if nodes > MAX_NODES {
                    return Err(Refusal::TooLarge);
                }
                (SExpr::Atom(text.to_owned()), pos)
            }
        };
        pos = next;
        if let Some(frame) = stack.last_mut() {
            frame.items.push(value);
            if frame.items.len() > MAX_LIST {
                return Err(Refusal::TooLarge);
            }
        } else {
            roots.push(value);
            if roots.len() > MAX_LIST {
                return Err(Refusal::TooLarge);
            }
        }
    }
    if !stack.is_empty() {
        return Err(Refusal::Syntax);
    }
    Ok(roots)
}

pub(crate) fn read(bytes: &[u8], max_depth: usize, budget: &mut Budget) -> Result<SExpr, Refusal> {
    let mut values = read_all(bytes, max_depth, budget)?;
    if values.len() != 1 {
        return Err(Refusal::Syntax);
    }
    values.pop().ok_or(Refusal::Syntax)
}

fn read_string(bytes: &[u8], start: usize, budget: &mut Budget) -> Result<(SExpr, usize), Refusal> {
    let mut out = Vec::new();
    let mut pos = start.checked_add(1).ok_or(Refusal::TooLarge)?;
    loop {
        budget.tick()?;
        let &byte = bytes.get(pos).ok_or(Refusal::Syntax)?;
        match byte {
            b'"' => {
                return Ok((SExpr::String(out), pos));
            }
            b'\\' => {
                let &escape = bytes
                    .get(pos.checked_add(1).ok_or(Refusal::TooLarge)?)
                    .ok_or(Refusal::Syntax)?;
                if escape != b'x' {
                    return Err(Refusal::Syntax);
                }
                let high = hex(bytes
                    .get(pos.checked_add(2).ok_or(Refusal::TooLarge)?)
                    .ok_or(Refusal::Syntax)?)?;
                let low = hex(bytes
                    .get(pos.checked_add(3).ok_or(Refusal::TooLarge)?)
                    .ok_or(Refusal::Syntax)?)?;
                let decoded = high
                    .checked_mul(16)
                    .and_then(|v| v.checked_add(low))
                    .ok_or(Refusal::Overflow)?;
                if !matches!(decoded, 0x22 | 0x5c) && (0x20..=0x7e).contains(&decoded) {
                    return Err(Refusal::Syntax);
                }
                out.push(decoded);
                pos = pos.checked_add(4).ok_or(Refusal::TooLarge)?;
            }
            0x20..=0x7e => {
                out.push(byte);
                pos = pos.checked_add(1).ok_or(Refusal::TooLarge)?;
            }
            _ => return Err(Refusal::Syntax),
        }
    }
}

fn hex(byte: &u8) -> Result<u8, Refusal> {
    match byte {
        b'0'..=b'9' => byte.checked_sub(b'0').ok_or(Refusal::Syntax),
        b'a'..=b'f' => byte
            .checked_sub(b'a')
            .and_then(|v| v.checked_add(10))
            .ok_or(Refusal::Syntax),
        b'A'..=b'F' => byte
            .checked_sub(b'A')
            .and_then(|v| v.checked_add(10))
            .ok_or(Refusal::Syntax),
        _ => Err(Refusal::Syntax),
    }
}

pub(crate) fn expect_list<'a>(
    value: &'a SExpr,
    head: &str,
    len: usize,
) -> Result<&'a [SExpr], Refusal> {
    let items = value.list()?;
    if items.len() != len || !items.first().is_some_and(|v| v.is_atom(head)) {
        return Err(Refusal::Syntax);
    }
    items.get(1..).ok_or(Refusal::Syntax)
}
