//! Count kernel references across production files and shared include scopes.
use super::{Outcome, parse_shipped};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use syn::UseTree;

/// Uses of `name` in `code`, which is a token stream written out: every place
/// that writes it, called or not, except a definition, a method or a module of
/// the same name. A name too common to stand alone is given as `module::name`,
/// and a proved method as `.name`.
fn count_uses(code: &str, name: &str) -> usize {
    let needle = name.replace("::", " :: ").replace('.', ". ");
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(&needle)
        .filter(|(at, _)| {
            let before = code.get(..*at).unwrap_or_default();
            let after = code
                .get(at.saturating_add(needle.len())..)
                .unwrap_or_default();
            !before.ends_with(is_word)
                && !after.starts_with(is_word)
                && !after.starts_with(" ::")
                && ![". ", "fn ", "mod "]
                    .iter()
                    .any(|word| before.ends_with(word))
        })
        .count()
}

/// The same code without the text of its string literals and doc comments.
fn without_strings(code: &str) -> String {
    let mut kept = String::with_capacity(code.len());
    let (mut inside, mut escaped) = (false, false);
    for c in code.replace("'\"'", "''").chars() {
        match (inside, c) {
            (true, _) if escaped => escaped = false,
            (true, '\\') => escaped = true,
            (_, '"') => inside = !inside,
            (true, _) => {}
            (false, _) => kept.push(c),
        }
    }
    kept
}

/// Calls of a name that the file imports from the kernel's module, so that it
/// stands alone: `use turn::next;` and then `next(..)` or `map(next)`.
fn count_imported(code: &str, name: &str, imports: &BTreeSet<String>) -> usize {
    let Some((_, bare)) = name.rsplit_once("::").filter(|_| imports.contains(name)) else {
        return 0;
    };
    [
        format!("{bare} ("),
        format!("({bare})"),
        format!("({bare} ,"),
    ]
    .iter()
    .flat_map(|needle| code.match_indices(needle.as_str()))
    .filter(|(at, _)| {
        let before = code.get(..*at).unwrap_or_default();
        !before.ends_with(|c: char| c.is_alphanumeric() || c == '_')
            && ![". ", "fn ", ":: "]
                .iter()
                .any(|word| before.ends_with(word))
    })
    .count()
}

pub(super) fn count_all(code: &str, calls: &[String], imports: &BTreeSet<String>) -> usize {
    let code = &without_strings(code);
    calls
        .iter()
        .map(|name| count_uses(code, name).saturating_add(count_imported(code, name, imports)))
        .sum()
}

/// The last two names of every path that the file imports under its own name.
#[derive(Default)]
struct Imports(BTreeSet<String>);

impl Imports {
    fn collect(&mut self, tree: &UseTree, parent: &str) {
        let mut pending = vec![(tree, parent.to_owned())];
        while let Some((tree, parent)) = pending.pop() {
            match tree {
                UseTree::Path(path) => pending.push((&path.tree, path.ident.to_string())),
                UseTree::Name(name) => {
                    self.0.insert(format!("{parent}::{}", name.ident));
                }
                UseTree::Group(group) => {
                    pending.extend(group.items.iter().map(|tree| (tree, parent.clone())));
                }
                _ => {}
            }
        }
    }
}

impl<'ast> syn::visit::Visit<'ast> for Imports {
    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        self.collect(&item.tree, "");
    }
}

/// Files that `include!` ties together share one module, so an import in any of
/// them makes a name available in all.
fn included(path: &Path, text: &str) -> Vec<PathBuf> {
    let directory = path.parent().unwrap_or(path);
    text.split("include!(")
        .skip(1)
        .filter_map(|rest| rest.trim_start().strip_prefix('"')?.split_once('"'))
        .filter(|(name, _)| name.ends_with(".rs"))
        .filter_map(|(name, _)| directory.join(name).canonicalize().ok())
        .collect()
}

/// For each file of a group of included files, the whole group.
#[derive(Default)]
pub(super) struct Scopes(BTreeMap<PathBuf, BTreeSet<PathBuf>>);

impl Scopes {
    pub(super) fn of(root: &Path) -> Outcome<Self> {
        let mut scopes = Self::default();
        for path in production_sources(root)? {
            let path = path.canonicalize()?;
            let children = included(&path, &fs::read_to_string(&path)?);
            if !children.is_empty() {
                scopes.join(children.into_iter().chain([path]).collect());
            }
        }
        Ok(scopes)
    }

    fn join(&mut self, files: BTreeSet<PathBuf>) {
        let mut group = files.clone();
        for file in &files {
            group.extend(self.0.get(file).into_iter().flatten().cloned());
        }
        for file in group.clone() {
            self.0.insert(file, group.clone());
        }
    }

    pub(super) fn imports(&self, path: &Path) -> Outcome<BTreeSet<String>> {
        let path = path.canonicalize()?;
        let alone = BTreeSet::from([path.clone()]);
        let mut found = Imports::default();
        for file in self.0.get(&path).unwrap_or(&alone) {
            syn::visit::Visit::visit_file(&mut found, &parse_shipped(file)?);
        }
        Ok(found.0)
    }
}

fn is_test_path(path: &Path) -> bool {
    path.components().any(|part| {
        let part = part.as_os_str().to_string_lossy();
        let stem = part.strip_suffix(".rs").unwrap_or(&part);
        stem == "tests"
            || stem == "verification"
            || stem == "workspace_tests"
            || stem.ends_with("_tests")
            || stem.ends_with("_replay")
            || stem.starts_with("kani")
    })
}

fn sources(directory: &Path, found: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut pending = vec![directory.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in fs::read_dir(next)? {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push(path);
            }
        }
    }
    Ok(())
}

pub(super) fn production_sources(root: &Path) -> Outcome<Vec<PathBuf>> {
    let mut found = Vec::new();
    for package in fs::read_dir(root.join("crates"))? {
        let source = package?.path().join("src");
        if source.is_dir() {
            sources(&source, &mut found)?;
        }
    }
    found.retain(|path| {
        path.strip_prefix(root)
            .is_ok_and(|relative| !is_test_path(relative))
    });
    found.sort();
    Ok(found)
}
