//! What a cited range defines. A citation is right only if its text names one of these.
const ITEMS: &[&str] = &[
    "fn",
    "struct",
    "enum",
    "union",
    "trait",
    "type",
    "const",
    "static",
    "mod",
    "macro_rules",
    "impl",
    "use",
];
const QUALIFIERS: &[&str] = &["pub", "async", "unsafe", "extern", "default"];

/// The names of the items, fields, variants and imports in `lines[start..end]`, or of the
/// function or type around them if the range lies inside one. The range counts from line 1.
pub fn names(lines: &[String], start: usize, end: usize) -> Vec<String> {
    let first = start.saturating_sub(1);
    let span = lines.get(first..end).unwrap_or_default();
    let defined = span
        .iter()
        .flat_map(|line| defined_on(line))
        .collect::<Vec<_>>();
    if !defined.is_empty() {
        return defined;
    }
    let indent = span
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| indentation(line))
        .min();
    let around = lines.get(..first).unwrap_or_default().iter().rev();
    let mut inner = indent.unwrap_or(0);
    for line in around {
        let text = line.trim();
        if text.is_empty()
            || text.starts_with([')', '}', '{'])
            || indentation(line) >= inner && inner > 0
        {
            continue;
        }
        inner = indentation(line);
        let names = item_names(line);
        if !names.is_empty() {
            return names;
        }
        if inner == 0 {
            break;
        }
    }
    Vec::new()
}

fn indentation(line: &str) -> usize {
    line.chars().take_while(|ch| ch.is_whitespace()).count()
}

fn words(line: &str) -> Vec<&str> {
    line.split(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
        .filter(|word| !word.is_empty())
        .collect()
}

fn defined_on(line: &str) -> Vec<String> {
    let names = item_names(line);
    if names.is_empty() {
        field_or_variant(line).into_iter().collect()
    } else {
        names
    }
}

fn item_names(line: &str) -> Vec<String> {
    let line = line.trim();
    if line.starts_with("//") || line.starts_with('#') {
        return Vec::new();
    }
    let line = line
        .strip_prefix("pub(")
        .and_then(|rest| rest.split_once(')'))
        .map_or(line, |(_, rest)| rest.trim());
    let words = words(line);
    let mut rest = words
        .iter()
        .skip_while(|word| QUALIFIERS.contains(word) || **word == "C");
    let (Some(keyword), Some(name)) = (rest.next(), rest.next()) else {
        return Vec::new();
    };
    match *keyword {
        "const" if *name == "fn" => rest
            .next()
            .map(|name| (*name).to_owned())
            .into_iter()
            .collect(),
        _ if line
            .split_once("!(")
            .is_some_and(|(name, _)| name == *keyword) =>
        {
            words
                .iter()
                .skip(1)
                .map(|word| (*word).to_owned())
                .collect()
        }
        "impl" | "use" => words
            .iter()
            .skip(1)
            .map(|word| (*word).to_owned())
            .collect(),
        keyword if ITEMS.contains(&keyword) => vec![(*name).to_owned()],
        _ => Vec::new(),
    }
}

/// `name: Type,`, `Variant,`, `Variant(..)`, `Variant {` and `Variant = 3,`.
fn field_or_variant(line: &str) -> Option<String> {
    let line = line.trim();
    let line = line
        .strip_prefix("pub ")
        .or_else(|| line.strip_prefix("pub(crate) "))
        .unwrap_or(line);
    let length = line
        .find(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
        .unwrap_or(line.len());
    let (name, rest) = line.split_at_checked(length)?;
    let first = name.chars().next()?;
    let rest = rest.trim();
    let variant = first.is_uppercase()
        && (rest.is_empty() || rest.starts_with(['(', '{', '=']) || rest.starts_with(','));
    // One plain word such as `run` or `value` names nothing in particular.
    let field = name.contains('_')
        && first.is_lowercase()
        && rest.starts_with(':')
        && !rest.starts_with("::");
    let builtin = matches!(name, "Some" | "None" | "Ok" | "Err" | "Self");
    (!builtin && (variant || field)).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::names;

    fn at(source: &str, start: usize, end: usize) -> Vec<String> {
        names(
            &source.lines().map(str::to_owned).collect::<Vec<_>>(),
            start,
            end,
        )
    }

    #[test]
    fn items_fields_and_variants_define_their_names() {
        let source = "pub(crate) const fn alpha() {}\nstruct Beta {\n    pub gamma_ray: u8,\n    run: u8,\n}\nenum E {\n    Delta(u8),\n    Eps,\n}\nimpl Zeta for Eta {}";
        assert_eq!(at(source, 1, 1), ["alpha"]);
        assert_eq!(at(source, 2, 3), ["Beta", "gamma_ray"]);
        assert_eq!(at(source, 6, 7), ["E", "Delta"]);
        assert_eq!(at(source, 10, 10), ["Zeta", "for", "Eta"]);
    }

    #[test]
    fn a_body_line_belongs_to_the_function_around_it() {
        let source = "fn outer() {\n    if ready() {\n        flush();\n    }\n}\nfn other() {}";
        assert_eq!(at(source, 3, 3), ["outer"]);
        assert_eq!(at(source, 2, 4), ["outer"]);
        assert_eq!(at("// outer\n", 1, 1), Vec::<String>::new());
    }
}
