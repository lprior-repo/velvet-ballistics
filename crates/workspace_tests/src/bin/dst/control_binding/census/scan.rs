use super::super::source::{excluded, scan_lenient};
use super::effect::writes_shared_state;
use std::collections::BTreeSet;
use std::path::Path;
use syn::{FnArg, ImplItem, Item, Pat, Type};

const CRATES: [&str; 10] = [
    "vb_core",
    "vb_runtime",
    "vb_storage",
    "vb_ipc",
    "vb_http",
    "vb_compile",
    "vb_expr",
    "vb_yaml",
    "vb_validate",
    "velvet_ballistics",
];

pub(super) struct Function {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) line: usize,
    pub(super) mutator: bool,
}

pub(super) fn mutating(sig: &syn::Signature) -> bool {
    sig.inputs.iter().any(|input| match input {
        FnArg::Receiver(receiver) => receiver.reference.is_some() && receiver.mutability.is_some(),
        FnArg::Typed(typed) => {
            matches!(&*typed.ty, Type::Reference(reference) if reference.mutability.is_some())
                && !matches!(&*typed.pat, Pat::Wild(_))
        }
    })
}

fn record(
    functions: &mut Vec<Function>,
    prefix: &str,
    owner: &str,
    attrs: &[syn::Attribute],
    sig: &syn::Signature,
    body: &syn::Block,
) {
    if excluded(attrs) || attrs.iter().any(|attr| attr.path().is_ident("test")) {
        return;
    }
    let name = sig.ident.to_string();
    functions.push(Function {
        id: format!("{prefix}::{owner}{name}"),
        name,
        line: sig.fn_token.span.start().line,
        mutator: mutating(sig) || writes_shared_state(sig, body),
    });
}

fn macro_mutates(mac: &syn::Macro) -> bool {
    mac.tokens
        .to_string()
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .any(|word| word == "mut")
}

pub(super) fn refuse_macro(
    prefix: &str,
    attrs: &[syn::Attribute],
    mac: &syn::Macro,
) -> Result<(), String> {
    if excluded(attrs) || !macro_mutates(mac) {
        return Ok(());
    }
    Err(format!(
        "census cannot see through macro {}! in {prefix} that mentions mut",
        quote::ToTokens::to_token_stream(&mac.path)
    ))
}

pub(super) fn items(
    functions: &mut Vec<Function>,
    prefix: &str,
    scope: &str,
    list: &[Item],
) -> Result<(), String> {
    for item in list {
        match item {
            Item::Fn(item) => record(
                functions,
                prefix,
                scope,
                &item.attrs,
                &item.sig,
                &item.block,
            ),
            Item::Impl(item) if !excluded(&item.attrs) => {
                let owner = format!(
                    "{scope}{}::",
                    quote::ToTokens::to_token_stream(&item.self_ty)
                );
                for member in &item.items {
                    match member {
                        ImplItem::Fn(method) => {
                            record(
                                functions,
                                prefix,
                                &owner,
                                &method.attrs,
                                &method.sig,
                                &method.block,
                            );
                        }
                        ImplItem::Macro(mac) => refuse_macro(prefix, &mac.attrs, &mac.mac)?,
                        _ => {}
                    }
                }
            }
            Item::Trait(item) if !excluded(&item.attrs) => {
                let owner = format!("{scope}{}::", item.ident);
                for member in &item.items {
                    match member {
                        syn::TraitItem::Fn(method) => {
                            if let Some(body) = &method.default {
                                record(functions, prefix, &owner, &method.attrs, &method.sig, body);
                            }
                        }
                        syn::TraitItem::Macro(mac) => refuse_macro(prefix, &mac.attrs, &mac.mac)?,
                        _ => {}
                    }
                }
            }
            Item::Mod(m) if !excluded(&m.attrs) => {
                if let Some((_, children)) = &m.content {
                    let inner = format!("{scope}{}::", m.ident);
                    items(functions, prefix, &inner, children)?;
                }
            }
            Item::Macro(item) => refuse_macro(prefix, &item.attrs, &item.mac)?,
            _ => {}
        }
    }
    Ok(())
}

pub(super) fn functions(root: &Path) -> Result<Vec<Function>, String> {
    let mut found = Vec::new();
    for name in CRATES {
        let base = root.join("crates").join(name).join("src");
        let mut seen = BTreeSet::new();
        for entry in ["lib.rs", "main.rs"] {
            if !base.join(entry).is_file() {
                continue;
            }
            scan_lenient(
                &base,
                entry,
                &mut |path: &std::path::Path, list: &[Item]| {
                    if !seen.insert(path.to_path_buf()) {
                        return Ok(());
                    }
                    let relative = path.strip_prefix(&base).map_err(|e| e.to_string())?;
                    let prefix = format!("{name}/{}", relative.display());
                    items(&mut found, &prefix, "", list)
                },
            )?;
        }
    }
    Ok(found)
}
