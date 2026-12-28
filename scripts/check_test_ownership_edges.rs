//! The files a source file pulls in: `include!`, `#[path]` modules and plain `mod name;`.
use super::Token;
use super::check_test_ownership_scope::{closing_brace, starts};
use super::lexer::tokens;
use std::ops::Range;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub(crate) struct Edge {
    pub(crate) offset: usize,
    pub(crate) target: Target,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Include(String),
    /// The inline modules around a `#[path]` module, and its path.
    Path(Vec<String>, String),
    /// The inline modules around a plain `mod name;`, then the name.
    Module(Vec<String>),
}

impl Edge {
    /// Where the compiler looks for the file, in order.
    pub(crate) fn candidates(&self, source: &Path) -> Vec<PathBuf> {
        let directory = source.parent().map_or_else(PathBuf::new, Path::to_path_buf);
        let stem = source.file_stem().map_or_else(PathBuf::new, PathBuf::from);
        let owns_directory = ["lib", "main", "mod"]
            .iter()
            .any(|name| stem == Path::new(name));
        let module_directory = if owns_directory {
            directory.clone()
        } else {
            directory.join(stem)
        };
        match &self.target {
            Target::Include(path) => vec![directory.join(path)],
            Target::Path(inline, path) if inline.is_empty() => vec![directory.join(path)],
            Target::Path(inline, path) => {
                let inside = inline
                    .iter()
                    .fold(module_directory, |at, name| at.join(name));
                vec![inside.join(path), directory.join(path)]
            }
            Target::Module(names) => {
                let inside = |start: PathBuf| names.iter().fold(start, |at, name| at.join(name));
                [module_directory, directory]
                    .into_iter()
                    .map(inside)
                    .flat_map(|module| [module.with_extension("rs"), module.join("mod.rs")])
                    .collect()
            }
        }
    }
}

pub(crate) fn edges(source: &str, ranges: &[Range<usize>]) -> Vec<Edge> {
    all_edges(source)
        .into_iter()
        .filter(|edge| ranges.iter().any(|range| range.contains(&edge.offset)))
        .collect()
}

pub(crate) fn all_edges(source: &str) -> Vec<Edge> {
    let lexed = tokens(source);
    let inline = inline_modules(&lexed);
    let mut out = Vec::new();
    for (index, token) in lexed.iter().enumerate() {
        let tail = lexed.get(index..).unwrap_or_default();
        let target = if starts(tail, &["include", "!", "("]) {
            tail.get(3)
                .and_then(|next| string_literal(&next.text))
                .map(Target::Include)
        } else if starts(tail, &["mod"]) && tail.get(2).is_some_and(|next| next.text == ";") {
            tail.get(1).map(|name| match declared_path(&lexed, index) {
                Some(path) => Target::Path(names(&inline, token.start), path),
                None => {
                    let mut path = names(&inline, token.start);
                    path.push(name.text.trim_start_matches("r#").to_owned());
                    Target::Module(path)
                }
            })
        } else {
            None
        };
        if let Some(target) = target {
            out.push(Edge {
                offset: token.start,
                target,
            });
        }
    }
    out
}

fn names(inline: &[(Range<usize>, String)], offset: usize) -> Vec<String> {
    inline
        .iter()
        .filter(|(range, _)| range.contains(&offset))
        .map(|(_, outer)| outer.clone())
        .collect()
}

fn inline_modules(lexed: &[Token]) -> Vec<(Range<usize>, String)> {
    let mut out = Vec::new();
    for index in 0..lexed.len() {
        let tail = lexed.get(index..).unwrap_or_default();
        let open = index.saturating_add(2);
        if starts(tail, &["mod"])
            && let (Some(name), Some(brace)) = (tail.get(1), tail.get(2))
            && brace.text == "{"
            && let Some(close) = closing_brace(lexed, open).and_then(|close| lexed.get(close))
        {
            out.push((brace.start..close.end, name.text.clone()));
        }
    }
    out
}

/// The `#[path = "..."]` in the attributes in front of the `mod` at `index`.
fn declared_path(lexed: &[Token], index: usize) -> Option<String> {
    let before = lexed.get(..index)?;
    let start = before
        .iter()
        .rposition(|token| matches!(token.text.as_str(), ";" | "{" | "}"))
        .map_or(0, |at| at.saturating_add(1));
    let group = before.get(start..)?;
    (0..group.len()).find_map(|at| {
        let tail = group.get(at..)?;
        starts(tail, &["#", "[", "path", "="])
            .then(|| tail.get(4).and_then(|token| string_literal(&token.text)))
            .flatten()
    })
}

fn string_literal(token: &str) -> Option<String> {
    let body = token.strip_prefix('r').unwrap_or(token).trim_matches('#');
    (body.len() >= 2 && body.starts_with('"') && body.ends_with('"'))
        .then(|| body.trim_matches('"').to_owned())
}
