use super::parse_source;
use quote::ToTokens;
use std::path::Path;
use syn::{Expr, Item};

pub(super) fn excluded(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("cfg")
            && (attr.meta == syn::parse_quote!(cfg(test))
                || attr.meta == syn::parse_quote!(cfg(kani))
                || attr.meta == syn::parse_quote!(cfg(any(test, feature = "test-util")))
                || attr.meta == syn::parse_quote!(cfg(any(test, kani)))
                || attr.meta == syn::parse_quote!(cfg(any(kani, test)))
                || attr.meta == syn::parse_quote!(cfg(all(test, not(kani)))))
    })
}

pub(super) fn digest(items: &[Item]) -> blake3::Hash {
    let mut hash = blake3::Hasher::new();
    for item in items {
        if matches!(item, Item::Mod(module) if excluded(&module.attrs)) {
            continue;
        }
        hash.update(item.to_token_stream().to_string().as_bytes())
            .update(&[0]);
    }
    hash.finalize()
}

type Visitor<'a> = dyn FnMut(&Path, &[Item]) -> Result<(), String> + 'a;

pub(super) fn scan(base: &Path, name: &str, visit: &mut Visitor<'_>) -> Result<(), String> {
    let file = parse_source(base, name)?;
    let path = base.join(name);
    let source_dir = path.parent().ok_or("missing source directory")?;
    let module_dir = match path.file_stem() {
        Some(stem) if stem != "mod" => source_dir.join(stem),
        _ => source_dir.to_path_buf(),
    };
    collect(&path, &module_dir, &file.items, visit)
}

fn collect(
    path: &Path,
    module_base: &Path,
    items: &[Item],
    visit: &mut Visitor<'_>,
) -> Result<(), String> {
    visit(path, items)?;
    let base = path.parent().ok_or("missing source directory")?;
    for item in items {
        match item {
            Item::Macro(m) if m.mac.path.is_ident("include") && m.attrs.is_empty() => {
                let name = m
                    .mac
                    .parse_body::<syn::LitStr>()
                    .map_err(|e| e.to_string())?
                    .value();
                let file = parse_source(base, &name)?;
                collect(&base.join(name), module_base, &file.items, visit)?;
            }
            Item::Mod(m) if excluded(&m.attrs) => continue,
            Item::Macro(m) if excluded(&m.attrs) => continue,
            Item::Mod(m) => {
                if let Some((_, children)) = &m.content {
                    collect(
                        path,
                        &module_base.join(m.ident.to_string()),
                        children,
                        visit,
                    )?;
                } else if m.attrs.is_empty() {
                    let flat = format!("{}.rs", m.ident);
                    let nested = format!("{}/mod.rs", m.ident);
                    match (
                        module_base.join(&flat).is_file(),
                        module_base.join(&nested).is_file(),
                    ) {
                        (true, false) => scan(module_base, &flat, visit)?,
                        (false, true) => scan(module_base, &nested, visit)?,
                        _ => {
                            return Err(format!(
                                "missing or ambiguous source for module {}",
                                m.ident
                            ));
                        }
                    }
                } else if let [a] = m.attrs.as_slice() {
                    if !a.path().is_ident("path") {
                        return Err(format!("conditional module unhandled: {}", m.ident));
                    }
                    let syn::Meta::NameValue(n) = &a.meta else {
                        return Err("invalid module path".into());
                    };
                    let Expr::Lit(syn::ExprLit {
                        lit: syn::Lit::Str(name),
                        ..
                    }) = &n.value
                    else {
                        return Err("nonliteral module path".into());
                    };
                    scan(base, &name.value(), visit)?;
                } else {
                    return Err(format!(
                        "conditional or attributed module unhandled: {}",
                        m.ident
                    ));
                }
            }
            Item::Macro(m)
                if m.attrs.is_empty() && m.mac.path == syn::parse_quote!(std::thread_local) => {}
            Item::Macro(m) => {
                return Err(format!(
                    "unhandled macro in {}: {}",
                    path.display(),
                    m.mac.path.to_token_stream()
                ));
            }
            _ => {}
        }
    }
    Ok(())
}
