//! The target files that a Cargo.toml names.
/// The `path` of every `[lib]`, `[[bin]]`, `[[test]]`, `[[bench]]` and `[[example]]`.
pub(crate) fn target_paths(manifest: &str) -> Vec<String> {
    let targets = ["lib", "bin", "test", "bench", "example"];
    lines(manifest)
        .into_iter()
        .filter(|(table, _)| matches!(table.as_slice(), [name] if targets.contains(&name.as_str())))
        .filter_map(|(_, line)| field_value(&line, "path"))
        .collect()
}

/// The string that an inline table gives for `field`.
fn field_value(table: &str, field: &str) -> Option<String> {
    let outside = |at: usize| {
        table
            .get(..at)
            .is_some_and(|head| head.matches('"').count() % 2 == 0)
    };
    table.match_indices(field).find_map(|(at, _)| {
        let starts_word = !table
            .get(..at)?
            .ends_with(|ch: char| ch.is_alphanumeric() || ch == '-' || ch == '_');
        let rest = table
            .get(at.saturating_add(field.len())..)?
            .trim_start()
            .strip_prefix('=')?;
        (starts_word && outside(at)).then(|| quoted(rest)).flatten()
    })
}

fn quoted(text: &str) -> Option<String> {
    let text = text.trim_start();
    let quote = text.chars().next().filter(|ch| matches!(ch, '"' | '\''))?;
    text.get(1..)?
        .split_once(quote)
        .map(|(value, _)| value.to_owned())
}

/// Every line with the table it stands in. A header also stands in its own table, so
/// that `[dependencies.name]` counts without any key.
fn lines(manifest: &str) -> Vec<(Vec<String>, String)> {
    let mut table = Vec::new();
    let mut out = Vec::new();
    for raw in manifest.lines() {
        let line = without_comment(raw).trim();
        if let Some(header) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            if header.starts_with(|ch: char| ch.is_alphanumeric() || ch == '[') {
                table = segments(header.trim_matches(['[', ']']));
                out.push((table.clone(), String::new()));
                continue;
            }
        }
        if line.contains('=') {
            out.push((table.clone(), line.to_owned()));
        }
    }
    out
}

fn without_comment(line: &str) -> &str {
    let hash = line.match_indices('#').find(|(at, _)| {
        line.get(..*at)
            .is_some_and(|head| head.matches('"').count() % 2 == 0)
    });
    hash.and_then(|(at, _)| line.get(..at)).unwrap_or(line)
}

fn segments(header: &str) -> Vec<String> {
    let mut quote = None;
    let mut out = vec![String::new()];
    for ch in header.chars() {
        match (quote, ch) {
            (None, '"' | '\'') => quote = Some(ch),
            (Some(open), _) if open == ch => quote = None,
            (None, '.') => out.push(String::new()),
            (None, ' ') => {}
            _ => out
                .iter_mut()
                .last()
                .into_iter()
                .for_each(|part| part.push(ch)),
        }
    }
    out
}

/// The directories in which cargo looks for no target, because of `autotests = false` and the like.
pub(crate) fn undiscovered(manifest: &str) -> Vec<&'static str> {
    let switches = [
        ("autotests", "tests"),
        ("autobenches", "benches"),
        ("autoexamples", "examples"),
        ("autobins", "src/bin"),
    ];
    let package = lines(manifest)
        .into_iter()
        .filter(|(table, _)| table.as_slice() == ["package"]);
    package
        .filter_map(|(_, line)| {
            let (key, value) = line.split_once('=')?;
            let switch = switches.iter().find(|(name, _)| *name == key.trim())?;
            (value.trim() == "false").then_some(switch.1)
        })
        .collect()
}

/// Where cargo looks for a `[[bench]]` that has a name and no path.
pub(crate) fn default_paths(manifest: &str) -> Vec<String> {
    let places = [
        ("test", "tests"),
        ("bench", "benches"),
        ("example", "examples"),
        ("bin", "src/bin"),
    ];
    let named = lines(manifest).into_iter().filter_map(|(table, line)| {
        let [table] = table.as_slice() else {
            return None;
        };
        let (_, place) = places.iter().find(|(name, _)| name == table)?;
        let name = field_value(&line, "name")?;
        Some([
            format!("{place}/{name}.rs"),
            format!("{place}/{name}/main.rs"),
        ])
    });
    named.flatten().collect()
}
