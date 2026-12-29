//! Pins every production use of a proved function.
//!
//! `verification/verus/callers/<proof>.rs` holds the functions that use the
//! kernel, as they were reviewed. The gate fails when production differs from
//! them, or when any other production code calls the kernel.

#[path = "callers/usage.rs"]
mod usage;

use super::Check;
use quote::ToTokens;
use std::{collections::BTreeMap, error::Error, fs, path::Path};
use syn::{Attribute, Block, Expr, File, ImplItem, Item, ItemMod, Lit, Signature};
use usage::{Scopes, count_all, production_sources};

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
#[path = "callers/tests.rs"]
mod tests;
