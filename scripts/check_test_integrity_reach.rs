//! Whether a test reaches a helper function: an assertion in one that nothing calls checks nothing.
use super::check_test_integrity_functions::{Function, functions, owner, text};
use super::check_test_ownership::{Token, lexer_tokens};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const DIRECTORIES: &[&str] = &["crates", "fuzz", "tests"];

struct File {
    path: String,
    text: String,
}

pub(crate) struct Corpus {
    files: Vec<File>,
}

impl Corpus {
    pub(crate) fn read(root: &Path) -> Self {
        let mut files = Vec::new();
        let mut pending = DIRECTORIES
            .iter()
            .map(|name| root.join(name))
            .collect::<Vec<_>>();
        while let Some(directory) = pending.pop() {
            let entries = fs::read_dir(&directory).into_iter().flatten().flatten();
            for path in entries.map(|entry| entry.path()) {
                if path.is_dir() && !path.is_symlink() && !path.ends_with("target") {
                    pending.push(path);
                } else if path.extension().is_some_and(|extension| extension == "rs")
                    && let Ok(text) = fs::read_to_string(&path)
                    && let Some(path) = path.strip_prefix(root).ok().and_then(Path::to_str)
                {
                    let path = path.to_owned();
                    files.push(File { path, text });
                }
            }
        }
        Self { files }
    }

    /// Follows the callers of the function `name` in `path` until one of them is a test.
    pub(crate) fn test_reaches(&self, path: &str, name: &str) -> bool {
        let mut seen = BTreeSet::new();
        let mut pending = vec![(path.to_owned(), name.to_owned())];
        while let Some((path, name)) = pending.pop() {
            if !seen.insert((path.clone(), name.clone())) {
                continue;
            }
            for file in self.readers(&path, &name) {
                match callers(&file.text, &name) {
                    None => return true,
                    Some(names) => {
                        let names = names.into_iter().map(|name| (file.path.clone(), name));
                        pending.extend(names);
                    }
                }
            }
        }
        false
    }

    /// The files that could call it: those of its crate, and those that pull in its file.
    fn readers<'a>(&'a self, path: &str, name: &'a str) -> impl Iterator<Item = &'a File> {
        let package = package(path).to_owned();
        let file_name = path.rsplit('/').next().unwrap_or(path).to_owned();
        self.files.iter().filter(move |file| {
            file.text.contains(name)
                && (package == self::package(&file.path) || file.text.contains(&file_name))
        })
    }
}

/// `crates/vb_core` of a path in that crate.
fn package(path: &str) -> &str {
    let end = path.match_indices('/').nth(1).map_or(0, |(at, _)| at);
    path.get(..end).unwrap_or_default()
}

/// The functions that name `name`, or nothing if a test does. A place outside every function,
/// such as a macro or a table, counts as a test.
fn callers(source: &str, name: &str) -> Option<BTreeSet<String>> {
    let tokens = lexer_tokens(source);
    let functions = functions(&tokens);
    let mut found = BTreeSet::new();
    for at in 0..tokens.len() {
        if text(&tokens, at) != name || declares(&tokens, at) {
            continue;
        }
        match owner(&functions, at) {
            Some(Function { is_test: true, .. }) | None => return None,
            Some(caller) => {
                found.insert(caller.name.clone());
            }
        }
    }
    Some(found)
}

/// `fn name`, `mod name` and an import do not call anything.
fn declares(tokens: &[Token], at: usize) -> bool {
    let before = at.checked_sub(1).map_or("", |at| text(tokens, at));
    let statement = tokens.get(..at).unwrap_or_default().iter().rev();
    let mut words = statement.map(|token| token.text.as_str());
    let imported = words
        .by_ref()
        .take_while(|word| !matches!(*word, ";" | "}" | "(" | "=" | "!"))
        .any(|word| word == "use");
    matches!(before, "fn" | "mod") || imported
}
