//! Pins every production use of a proved function.
//!
//! `verification/verus/callers/<proof>.rs` holds the functions that use the
//! kernel, as they were reviewed. The gate fails when production differs from
//! them, or when any other production code calls the kernel.

use super::Check;
use quote::ToTokens;
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    path::{Path, PathBuf},
};
use syn::{Attribute, Block, Expr, File, ImplItem, Item, ItemMod, Lit, Signature, UseTree};

type Outcome<T> = Result<T, Box<dyn Error>>;

struct Function {
    owner: String,
    signature: Signature,
    body: Block,
}

struct Pinned {
    calls: Vec<String>,
    files: Vec<(String, Vec<Function>)>,
}

/// Code that no shipped binary contains.
fn is_test_only(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        if attribute.path().is_ident("test") {
            return true;
        }
        if !attribute.path().is_ident("cfg") {
            return false;
        }
        let condition = attribute.meta.to_token_stream().to_string();
        [
            "cfg (test)",
            "cfg (kani)",
            "cfg (all (test",
            "cfg (all (kani",
        ]
        .iter()
        .any(|prefix| condition.starts_with(prefix))
    })
}

fn attributes(item: &Item) -> &[Attribute] {
    match item {
        Item::Const(item) => &item.attrs,
        Item::Fn(item) => &item.attrs,
        Item::Impl(item) => &item.attrs,
        Item::Macro(item) => &item.attrs,
        Item::Mod(item) => &item.attrs,
        Item::Static(item) => &item.attrs,
        Item::Trait(item) => &item.attrs,
        Item::Use(item) => &item.attrs,
        _ => &[],
    }
}

fn shipped(items: Vec<Item>) -> Vec<Item> {
    items
        .into_iter()
        .filter(|item| !is_test_only(attributes(item)))
        .map(|item| match item {
            Item::Mod(mut module) => {
                module.content = module.content.map(|(brace, items)| (brace, shipped(items)));
                Item::Mod(module)
            }
            Item::Impl(mut block) => {
                block.items.retain(
                    |item| !matches!(item, ImplItem::Fn(method) if is_test_only(&method.attrs)),
                );
                Item::Impl(block)
            }
            other => other,
        })
        .collect()
}

fn functions(items: &[Item]) -> Vec<Function> {
    let mut found = Vec::new();
    for item in items {
        match item {
            Item::Fn(function) => found.push(Function {
                owner: String::new(),
                signature: function.sig.clone(),
                body: (*function.block).clone(),
            }),
            Item::Impl(block) => {
                let owner = block
                    .trait_
                    .as_ref()
                    .map_or_else(String::new, |(_, path, _)| {
                        format!("{} for ", path.to_token_stream())
                    })
                    + &block.self_ty.to_token_stream().to_string();
                found.extend(block.items.iter().filter_map(|item| match item {
                    ImplItem::Fn(method) => Some(Function {
                        owner: owner.clone(),
                        signature: method.sig.clone(),
                        body: method.block.clone(),
                    }),
                    _ => None,
                }));
            }
            _ => {}
        }
    }
    found
}

fn string(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Lit(literal) => match &literal.lit {
            Lit::Str(text) => Some(text.value()),
            _ => None,
        },
        _ => None,
    }
}

fn strings(expr: &Expr) -> Option<Vec<String>> {
    match expr {
        Expr::Array(array) => array.elems.iter().map(string).collect(),
        _ => None,
    }
}

fn module_path(module: &ItemMod) -> Option<String> {
    module.attrs.iter().find_map(|attribute| {
        let pair = attribute.meta.require_name_value().ok()?;
        pair.path.is_ident("path").then(|| string(&pair.value))?
    })
}

fn pinned(source: &str) -> Outcome<Pinned> {
    let mut result = Pinned {
        calls: Vec::new(),
        files: Vec::new(),
    };
    for item in syn::parse_file(source)?.items {
        match item {
            Item::Const(list) if list.ident == "CALLS" => {
                result.calls = strings(&list.expr).ok_or("CALLS is not a list of names")?;
            }
            Item::Mod(module) => {
                let path = module_path(&module).ok_or("a pinned module names no file")?;
                let (_, items) = module.content.ok_or("a pinned module has no body")?;
                result.files.push((path, functions(&items)));
            }
            _ => return Err("unexpected item in a callers file".into()),
        }
    }
    if result.calls.is_empty() || result.files.iter().any(|(_, list)| list.is_empty()) {
        return Err("a callers file pins nothing".into());
    }
    Ok(result)
}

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

fn count_all(code: &str, calls: &[String], imports: &BTreeSet<String>) -> usize {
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
struct Scopes(BTreeMap<PathBuf, BTreeSet<PathBuf>>);

impl Scopes {
    fn of(root: &Path) -> Outcome<Self> {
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

    fn imports(&self, path: &Path) -> Outcome<BTreeSet<String>> {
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

fn production_sources(root: &Path) -> Outcome<Vec<PathBuf>> {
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

fn parse_shipped(path: &Path) -> Outcome<File> {
    let text = fs::read_to_string(path)?;
    let mut file = syn::parse_file(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    file.items = shipped(file.items);
    Ok(file)
}

/// Imports only make a name available, unless they rename it.
fn is_plain_import(item: &Item) -> bool {
    matches!(item, Item::Use(import) if !import.to_token_stream().to_string().contains(" as "))
}

fn written(items: &[Item]) -> String {
    items
        .iter()
        .filter(|item| !is_plain_import(item))
        .map(|item| item.to_token_stream().to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

fn check_pinned(root: &Path, path: &str, expected: &[Function]) -> Check {
    let actual = functions(&parse_shipped(&root.join(path))?.items);
    for pin in expected {
        let name = &pin.signature.ident;
        let mut same = actual
            .iter()
            .filter(|f| f.owner == pin.owner && f.signature.ident == *name);
        match (same.next(), same.next()) {
            (Some(found), None) if found.signature == pin.signature && found.body == pin.body => {}
            _ => return Err(format!("ERROR: {name} in {path} differs from its pinned use").into()),
        }
    }
    Ok(())
}

fn expected_calls<'a>(
    root: &Path,
    scopes: &Scopes,
    pins: &'a Pinned,
) -> Outcome<BTreeMap<&'a str, usize>> {
    let mut expected = BTreeMap::new();
    for (path, functions) in &pins.files {
        let imports = scopes.imports(&root.join(path))?;
        let calls: usize = functions
            .iter()
            .map(|f| count_all(&f.body.to_token_stream().to_string(), &pins.calls, &imports))
            .sum();
        let count: &mut usize = expected.entry(path.as_str()).or_insert(0);
        *count = count.saturating_add(calls);
    }
    Ok(expected)
}

/// Checks the pins, then that no unpinned production code calls the kernel.
pub(super) fn check(root: &Path, pins: &Path, kernel: &Path) -> Check {
    let pins =
        pinned(&fs::read_to_string(pins).map_err(|e| format!("ERROR: {}: {e}", pins.display()))?)?;
    for (path, functions) in &pins.files {
        check_pinned(root, path, functions)?;
    }
    let scopes = Scopes::of(root)?;
    let mut expected = expected_calls(root, &scopes, &pins)?;
    if expected.values().sum::<usize>() == 0 {
        return Err("ERROR: no pinned function calls the kernel".into());
    }
    let kernel = kernel.canonicalize()?;
    for path in production_sources(root)? {
        if path.canonicalize()? == kernel {
            continue;
        }
        let relative = path.strip_prefix(root)?.to_string_lossy().into_owned();
        let pinned = expected.remove(relative.as_str()).unwrap_or_default();
        let text = fs::read_to_string(&path)?;
        let named = |call: &String| text.contains(call.rsplit("::").next().unwrap_or(call));
        if !pins.calls.iter().any(named) {
            continue;
        }
        let file = parse_shipped(&path)?;
        if count_all(&written(&file.items), &pins.calls, &scopes.imports(&path)?) != pinned {
            return Err(format!("ERROR: {relative} calls a proved kernel outside its pins").into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::check;
    use std::{fs, path::Path};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    const PIN: &str = r#"
        const CALLS: [&str; 1] = ["settle"];
        #[path = "crates/a/src/user.rs"]
        mod user { impl Shard { fn deliver(&self) -> bool { settle(self.failed, self.before) } } }
    "#;
    const USER: &str =
        "impl Shard { /// Kept.\n fn deliver(&self) -> bool { settle(self.failed, self.before) } }";

    fn tree(user: &str, other: &str) -> std::io::Result<tempfile::TempDir> {
        let dir = tempfile::tempdir()?;
        let source = dir.path().join("crates/a/src");
        fs::create_dir_all(&source)?;
        fs::write(source.join("user.rs"), user)?;
        fs::write(source.join("other.rs"), other)?;
        fs::write(
            source.join("kernel.rs"),
            "fn settle(a: bool, b: u64) -> bool { a }",
        )?;
        fs::write(dir.path().join("pins.rs"), PIN)?;
        Ok(dir)
    }

    fn accepts(user: &str, other: &str) -> Result<bool, Box<dyn std::error::Error>> {
        let dir = tree(user, other)?;
        let root: &Path = dir.path();
        Ok(check(
            root,
            &root.join("pins.rs"),
            &root.join("crates/a/src/kernel.rs"),
        )
        .is_ok())
    }

    #[test]
    fn a_kernel_is_bound_only_while_every_use_is_the_reviewed_one() -> TestResult {
        for (user, other, expected) in [
            (USER.to_owned(), "", true),
            (USER.replace("self.failed", "true"), "", false),
            (
                USER.replace("self.before)", "self.before);\n true"),
                "",
                false,
            ),
            (USER.replace("fn deliver", "fn renamed"), "", false),
            (USER.to_owned(), "fn stray() { settle(true, 0); }", false),
            (
                USER.to_owned(),
                "use kernel::settle as s; fn f() { s(true, 0); }",
                false,
            ),
            (
                USER.to_owned(),
                "#[cfg(test)] mod tests { fn t() { settle(true, 0); } }",
                true,
            ),
            (
                USER.to_owned(),
                "fn f(x: Option<bool>) { x.map(settle); }",
                false,
            ),
            (
                USER.to_owned(),
                "/// Calls `settle`.\nfn f() { log(\"settle\"); }",
                true,
            ),
            (USER.to_owned(), "fn f(x: X) { x.settle(1); }", true),
            (
                format!("{USER} fn second() {{ settle(false, 1); }}"),
                "",
                false,
            ),
        ] {
            if accepts(&user, other)? != expected {
                return Err(format!("{user} with {other:?} should be {expected}").into());
            }
        }
        Ok(())
    }

    #[test]
    fn a_common_name_counts_where_it_is_imported() -> TestResult {
        let dir = tree(
            "use super::kernel::{Verdict, settle}; fn deliver() -> bool { settle(true, 0) }",
            "fn settle() {} fn f() { settle() }",
        )?;
        let root = dir.path();
        let pins = r#"
            const CALLS: [&str; 1] = ["kernel::settle"];
            #[path = "crates/a/src/user.rs"]
            mod user { fn deliver() -> bool { settle(true, 0) } }
        "#;
        fs::write(root.join("pins.rs"), pins)?;
        let kernel = root.join("crates/a/src/kernel.rs");
        check(root, &root.join("pins.rs"), &kernel)?;
        let other = root.join("crates/a/src/other.rs");
        // The import stands in the file that includes this one.
        fs::write(&other, "fn f() { settle(false, 1) }")?;
        let user = root.join("crates/a/src/user.rs");
        let text = fs::read_to_string(&user)?;
        fs::write(&user, format!("{text} include!(\"other.rs\");"))?;
        if check(root, &root.join("pins.rs"), &kernel).is_ok() {
            return Err("a call in an included file was accepted".into());
        }
        fs::write(&user, text)?;
        for stray in ["fn f() { settle(false, 1) }", "fn f() { g(settle) }"] {
            fs::write(&other, format!("use crate::kernel::settle; {stray}"))?;
            if check(root, &root.join("pins.rs"), &kernel).is_ok() {
                return Err(format!("{stray} was accepted").into());
            }
        }
        Ok(())
    }

    #[test]
    fn a_pin_that_calls_nothing_is_refused() -> TestResult {
        let dir = tree("impl Shard { fn deliver(&self) -> bool { true } }", "")?;
        let root = dir.path();
        fs::write(
            root.join("pins.rs"),
            PIN.replace("settle(self.failed, self.before)", "true"),
        )?;
        let kernel = root.join("crates/a/src/kernel.rs");
        if check(root, &root.join("pins.rs"), &kernel).is_ok() {
            return Err("a pin without a call was accepted".into());
        }
        Ok(())
    }
}
