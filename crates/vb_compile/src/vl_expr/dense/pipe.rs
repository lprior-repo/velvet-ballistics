//! Lower top-level collection pipes before the ordinary expression parser.
//! This pass validates pipe structure. The caller still checks each expression.
#[cfg(test)]
mod tests;

type Checked<T> = Result<T, &'static str>;
const LIMIT: usize = 4_096;
const STAGES: usize = 10;
const BAD: &str = "E_PIPE";

pub(super) fn normalize(input: &str) -> Result<String, &'static str> {
    if input.len() > LIMIT {
        return Err("E_SIZE");
    }
    let mut parts = split(input, Mode::Pipeline)?.into_iter();
    let mut expression = parts.next().ok_or(BAD)?.to_owned();
    let mut chain = expression == "in.rows";
    for stage in parts {
        (expression, chain) = lower(&expression, stage, chain)?;
    }
    Ok(expression)
}

fn lower(head: &str, stage: &str, chain: bool) -> Checked<(String, bool)> {
    let (name, tail) = stage.split_once('(').ok_or(BAD)?;
    let body = tail.strip_suffix(')').ok_or(BAD)?;
    if name == "size" && body.is_empty() {
        return Ok((join(&["len(", head, ")"])?, false));
    }
    let args = split(body, Mode::Arguments)?;
    match (name, args.len()) {
        ("map" | "filter", 1) if chain => Ok((join(&[head, ".", name, "(x,", body, ")"])?, true)),
        ("map" | "filter", 1) | ("fold", 2) => {
            Ok((join(&[name, "(", head, ",", body, ")"])?, false))
        }
        ("all" | "exists" | "exists_one", 1) => {
            Ok((join(&["(", head, ").", name, "(x,", body, ")"])?, true))
        }
        _ => Err(BAD),
    }
}

fn join(parts: &[&str]) -> Checked<String> {
    let mut bytes = 0_usize;
    for part in parts {
        bytes = bytes.checked_add(part.len()).ok_or("E_SIZE")?;
        if bytes > LIMIT {
            return Err("E_SIZE");
        }
    }
    Ok(parts.concat())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Pipeline,
    Arguments,
}

fn split(input: &str, mode: Mode) -> Checked<Vec<&str>> {
    let mut fields = Vec::new();
    let limit = if mode == Mode::Pipeline { STAGES } else { 1 };
    let mut stack = Vec::new();
    let mut bytes = input.bytes().enumerate().peekable();
    let mut start = 0;
    while let Some((i, b)) = bytes.next() {
        let width = separator(&mut bytes, &mut stack, b, mode)?;
        if width > 0 {
            fields.push(field(input, start, i)?);
            if fields.len() > limit {
                return Err("E_LIMIT");
            }
            start = i.checked_add(width).ok_or("E_SIZE")?;
        }
    }
    if !stack.is_empty() {
        return Err(BAD);
    }
    fields.push(field(input, start, input.len())?);
    Ok(fields)
}

fn field(input: &str, start: usize, end: usize) -> Checked<&str> {
    input.get(start..end).filter(|s| !s.is_empty()).ok_or(BAD)
}

type Cursor<'a> = std::iter::Peekable<std::iter::Enumerate<std::str::Bytes<'a>>>;

fn separator(bytes: &mut Cursor<'_>, stack: &mut Vec<u8>, b: u8, mode: Mode) -> Checked<usize> {
    match b {
        b'"' => quoted(bytes)?,
        b'(' => stack.push(b')'),
        b'[' => stack.push(b']'),
        b'{' => stack.push(b'}'),
        b')' | b']' | b'}' => close(stack, b)?,
        b'|' => return bar(bytes, stack.is_empty() && mode == Mode::Pipeline),
        b',' if stack.is_empty() && mode == Mode::Arguments => return Ok(1),
        b',' if stack.is_empty() => return Err(BAD),
        _ if b.is_ascii_whitespace() || b.is_ascii_control() => return Err(BAD),
        _ => (),
    }
    Ok(0)
}

fn close(stack: &mut Vec<u8>, b: u8) -> Checked<()> {
    if stack.pop() != Some(b) {
        return Err(BAD);
    }
    Ok(())
}

fn bar(bytes: &mut Cursor<'_>, top: bool) -> Checked<usize> {
    match bytes.next() {
        Some((_, b'>')) if top => Ok(2),
        Some((_, b'|')) if !matches!(bytes.peek(), Some((_, b'|' | b'>'))) => Ok(0),
        _ => Err(BAD),
    }
}

fn quoted(bytes: &mut Cursor<'_>) -> Checked<()> {
    let mut escaped = false;
    for (_, b) in bytes {
        if escaped {
            if !matches!(b, b'"' | b'\\' | b'n' | b'r' | b't') {
                return Err(BAD);
            }
            escaped = false;
        } else if b == b'"' {
            return Ok(());
        } else if b == b'\\' {
            escaped = true;
        } else if b.is_ascii_control() {
            return Err(BAD);
        }
    }
    Err(BAD)
}
