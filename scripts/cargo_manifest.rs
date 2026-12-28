//! The dependencies a Cargo.toml names, in every form Cargo accepts.
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    Shipped,
    Development,
    /// Under `cfg(kani)` exactly, which only the Kani compiler sets.
    Verification,
}

/// Every name a dependency goes by: its key, its package and the directory of its path.
pub(crate) type Dependencies = BTreeSet<(Kind, String)>;

/// `workspace` maps the keys of `[workspace.dependencies]` to package names, because
/// `fmt.workspace = true` names a package that only the root manifest shows.
pub(crate) fn dependencies(manifest: &str, workspace: &BTreeMap<String, String>) -> Dependencies {
    let mut out = Dependencies::new();
    for (table, line) in lines(manifest) {
        let Some((kind, named)) = dependency_table(&table) else {
            continue;
        };
        let Some((key, value)) = line.split_once('=') else {
            out.extend(named.map(|name| (kind, name)));
            continue;
        };
        let (key, field) = match key.trim().split_once('.') {
            Some((name, field)) => (unquoted(name), Some(field.trim())),
            None => (unquoted(key), None),
        };
        let name = named.clone().unwrap_or_else(|| key.clone());
        out.extend(workspace.get(&name).map(|package| (kind, package.clone())));
        let field = if named.is_some() {
            Some(key.as_str())
        } else {
            field
        };
        out.extend(
            names_in(field, value)
                .into_iter()
                .map(|alias| (kind, alias)),
        );
        out.insert((kind, name));
    }
    out
}

/// The package behind each key of the root manifest's `[workspace.dependencies]`.
pub(crate) fn workspace_packages(manifest: &str) -> BTreeMap<String, String> {
    lines(manifest)
        .into_iter()
        .filter(|(table, _)| table.as_slice() == ["workspace", "dependencies"])
        .filter_map(|(_, line)| {
            let (key, value) = line.split_once('=')?;
            let package = field_value(value, "package")?;
            Some((unquoted(key.split('.').next()?), package))
        })
        .collect()
}

/// The `path` of every `[lib]`, `[[bin]]`, `[[test]]`, `[[bench]]` and `[[example]]`.
pub(crate) fn target_paths(manifest: &str) -> Vec<String> {
    let targets = ["lib", "bin", "test", "bench", "example"];
    lines(manifest)
        .into_iter()
        .filter(|(table, _)| matches!(table.as_slice(), [name] if targets.contains(&name.as_str())))
        .filter_map(|(_, line)| field_value(&line, "path"))
        .collect()
}

/// `[dependencies]`, `[target.'cfg(unix)'.dev-dependencies]` or `[dependencies.name]`.
fn dependency_table(table: &[String]) -> Option<(Kind, Option<String>)> {
    let (kani, rest) = match table {
        [target, cfg, rest @ ..] if target == "target" => (cfg == "cfg(kani)", rest),
        _ => (false, table),
    };
    let (first, rest) = rest.split_first()?;
    let kind = match first.as_str() {
        "dependencies" | "build-dependencies" | "dev-dependencies" if kani => Kind::Verification,
        "dependencies" | "build-dependencies" => Kind::Shipped,
        "dev-dependencies" => Kind::Development,
        _ => return None,
    };
    Some((kind, rest.first().cloned()))
}

fn names_in(field: Option<&str>, value: &str) -> Vec<String> {
    let table = value.trim();
    let find = |wanted: &str| match field {
        Some(name) if name == wanted => quoted(table),
        Some(_) => None,
        None => field_value(table, wanted),
    };
    let directory = find("path").and_then(|path| {
        path.trim_end_matches('/')
            .rsplit('/')
            .next()
            .map(str::to_owned)
    });
    find("package")
        .into_iter()
        .chain(directory)
        .filter(|name| !name.is_empty())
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

fn unquoted(text: &str) -> String {
    text.trim().trim_matches(['"', '\'']).to_owned()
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

pub(crate) fn self_test() -> bool {
    let workspace = workspace_packages(
        "[workspace.dependencies]\nfmt = { version = \"1\", package = \"serde_json\" }\nserde = \"1\"\n",
    );
    let cases = [
        ("[dependencies]\nserde_json = \"1\"", true),
        ("[dependencies]\nserde_json.workspace = true", true),
        ("[dependencies]\n\"serde_json\" = \"1\"", true),
        ("[dependencies]\nfmt.workspace = true", true),
        ("[dependencies]\nfmt = { workspace = true }", true),
        (
            "[dependencies]\nx = { version = \"1\", package = \"serde_json\" }",
            true,
        ),
        ("[dependencies]\nx.package = \"serde_json\"", true),
        ("[dependencies]\nx = { path = \"../serde_json/\" }", true),
        ("[dependencies.serde_json]\nversion = \"1\"", true),
        ("[dependencies.serde_json]", true),
        ("[dependencies.x]\npackage = \"serde_json\"", true),
        (
            "[target.'cfg(unix)'.dependencies]\nserde_json = \"1\"",
            true,
        ),
        (
            "[target.'cfg(any(unix, target_os = \"x.y\"))'.dependencies.serde_json]\nversion = \"1\"",
            true,
        ),
        (
            "[build-dependencies]\nserde_json = \"1\" # used by build.rs",
            true,
        ),
        (
            "[target.'cfg(not(kani))'.dependencies]\nserde_json = \"1\"",
            true,
        ),
        (
            "[target.'cfg(any(kani, unix))'.dependencies]\nserde_json = \"1\"",
            true,
        ),
        (
            "[target.'cfg(kani)'.dependencies]\nx = \"1\"\n[dependencies]\nserde_json = \"1\"",
            true,
        ),
        (
            "[target.'cfg(kani)'.dependencies]\nserde_json = \"1\"",
            false,
        ),
        ("[dev-dependencies]\nserde_json.workspace = true", false),
        ("[features]\nserde_json = []", false),
        (
            "[dependencies]\n# serde_json = \"1\"\nserde = { version = \"1\", features = [\n  \"derive\",\n] }",
            false,
        ),
    ];
    let wanted = (Kind::Shipped, "serde_json".to_owned());
    cases.into_iter().fold(true, |all, (manifest, expected)| {
        let passed = dependencies(manifest, &workspace).contains(&wanted) == expected;
        if !passed {
            eprintln!("SelfTest: FAIL expected={expected} for {manifest:?}");
        }
        passed && all
    })
}
