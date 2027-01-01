use super::{Check, Expr, need};

pub(super) fn write(root: &Expr) -> Check<String> {
    let mut pending = vec![(root, false)];
    let mut out = Vec::<String>::new();
    while let Some((node, second)) = pending.pop() {
        let (name, children) = match node {
            Expr::List(xs) => ("[]", xs),
            Expr::Call(name, args) => (name.as_str(), args),
            _ => {
                out.push(literal(node)?);
                continue;
            }
        };
        if second {
            let base = out.len().checked_sub(children.len()).ok_or("E_ARITY")?;
            let mut args = out.split_off(base);
            for (i, (arg, child)) in args.iter_mut().zip(children).enumerate() {
                if grouped(name, i, child) {
                    *arg = format!("({arg})");
                }
            }
            let text = render(name, &args)?;
            need(text.len() <= 16384, "E_SIZE")?;
            out.push(text);
        } else {
            pending.push((node, true));
            pending.extend(children.iter().rev().map(|v| (v, false)));
        }
    }
    let s = out.pop().ok_or("E_SYNTAX")?;
    need(super::parse::parse(&s)? == *root, "E_EXPAND")?;
    Ok(s)
}

fn grouped(parent: &str, index: usize, child: &Expr) -> bool {
    let Expr::Call(name, _) = child else {
        return false;
    };
    let Some(a) = power(name) else { return false };
    if matches!(parent, "map" | "filter" | "all" | "exists" | "exists_one") {
        return index == 0;
    }
    let Some(b) = power(parent) else { return false };
    a < b || (a == b && (index > 0 || b == 4))
}

fn power(name: &str) -> Option<u8> {
    if matches!(name, "neg" | "!") {
        Some(7)
    } else {
        super::parse::precedence(name)
    }
}

fn literal(e: &Expr) -> Check<String> {
    Ok(match e {
        Expr::Bool(x) => x.to_string(),
        Expr::Int(x) => x.to_string(),
        Expr::Null => "null".into(),
        Expr::Unit => "unit".into(),
        Expr::Float(x) | Expr::Path(x) => x.clone(),
        Expr::Text(t) => format!(
            "\"{}\"",
            t.replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('\n', "\\n")
                .replace('\r', "\\r")
                .replace('\t', "\\t")
        ),
        _ => return Err("E_SYNTAX"),
    })
}
fn render(name: &str, args: &[String]) -> Check<String> {
    match (name, args) {
        ("[]", _) => Ok(format!("[{}]", args.join(","))),
        ("neg", [s]) => Ok(format!("-{s}")),
        ("!", [s]) => Ok(format!("!{s}")),
        ("map" | "filter" | "exists" | "all" | "exists_one", [x, y]) => {
            Ok(format!("{x}.{name}(x,{y})"))
        }
        (
            "+" | "-" | "*" | "/" | "%" | "==" | "!=" | ">" | "<" | "<=" | ">=" | "&&" | "||",
            [x, y],
        ) => Ok(format!("{x}{name}{y}")),
        (n, _) if n.starts_with('{') => {
            let keys = n
                .strip_prefix('{')
                .and_then(|v| v.strip_suffix('}'))
                .ok_or("E_SYNTAX")?;
            let fields = keys
                .split(',')
                .zip(args)
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>();
            Ok(format!("{{{}}}", fields.join(",")))
        }
        _ => Ok(format!("{name}({})", args.join(","))),
    }
}
