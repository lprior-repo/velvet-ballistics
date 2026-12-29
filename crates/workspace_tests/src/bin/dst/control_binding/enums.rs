use std::collections::BTreeSet;
use std::path::Path;
use syn::Item;

pub(super) fn enum_variants(
    file: &syn::File,
    name: &str,
    path: &Path,
) -> Result<Vec<String>, String> {
    let mut found = None;
    for item in &file.items {
        let Item::Enum(item) = item else { continue };
        if item.ident != name {
            continue;
        }
        if found.is_some() {
            return Err(format!(
                "{} declares enum {name} more than once",
                path.display()
            ));
        }
        found = Some(item);
    }
    let item = found.ok_or_else(|| format!("{} is missing enum {name}", path.display()))?;
    reject_conditional_attrs(&item.attrs, &format!("enum {name}"), path)?;
    let mut seen = BTreeSet::new();
    let variants = item
        .variants
        .iter()
        .map(|variant| {
            reject_conditional_attrs(
                &variant.attrs,
                &format!("variant {name}::{}", variant.ident),
                path,
            )?;
            if (!matches!(name, "ShardCommand" | "JournalEvent" | "CompiledNodeKind")
                && !matches!(&variant.fields, syn::Fields::Unit))
                || variant.discriminant.is_some()
            {
                return Err(format!(
                    "{} enum {name} has unsupported non-unit variant {}",
                    path.display(),
                    variant.ident
                ));
            }
            let variant_name = variant.ident.to_string();
            if !seen.insert(variant_name.clone()) {
                return Err(format!(
                    "{} enum {name} declares variant {variant_name} more than once",
                    path.display()
                ));
            }
            Ok(variant_name)
        })
        .collect::<Result<Vec<_>, String>>()?;
    if variants.is_empty() {
        return Err(format!("{} enum {name} has no variants", path.display()));
    }
    Ok(variants)
}

pub(super) fn reject_conditional_attrs(
    attrs: &[syn::Attribute],
    subject: &str,
    path: &Path,
) -> Result<(), String> {
    if attrs.iter().any(|attribute| {
        if !attribute.path().is_ident("cfg_attr") {
            return attribute.path().is_ident("cfg");
        }
        let derives: syn::Attribute = match subject {
            "enum LifecycleState" | "enum LifecycleCommand" => {
                // lifecycle_policy verifies the file, not individual enums.
                return *attribute != syn::parse_quote!(#[cfg_attr(not(verus_keep_ghost), derive(Debug, PartialEq, Eq))]);
            }
            "enum StepState" => syn::parse_quote!(#[cfg_attr(not(verus_keep_ghost), derive(Debug, PartialEq, Eq, serde::Serialize))]),
            "enum RuntimeState" | "enum RuntimeEvent" => syn::parse_quote!(#[cfg_attr(not(verus_keep_ghost), derive(Debug, PartialEq, Eq))]),
            _ => return true,
        };
        *attribute != derives && *attribute != syn::parse_quote!(#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)])
    }) {
        return Err(format!(
            "{} {subject} uses #[cfg] or #[cfg_attr]; conditional enum domains are unsupported",
            path.display()
        ));
    }
    Ok(())
}

#[test]
fn lifecycle_derives_do_not_permit_conditional_domains() -> Result<(), String> {
    let path = Path::new("lifecycle_policy.rs");
    for name in ["LifecycleState", "LifecycleCommand"] {
        let parse = |attrs: &str, variant: &str| {
            let source = format!("{attrs} enum {name} {{ {variant} Active }}");
            let file = syn::parse_file(&source).map_err(|error| error.to_string())?;
            enum_variants(&file, name, path)
        };
        let derives = "#[cfg_attr(not(verus_keep_ghost), derive(Debug, PartialEq, Eq))]";
        if parse(derives, "")? != ["Active"] {
            return Err(format!("unexpected domain for {name}"));
        }
        for attr in [
            "#[cfg(test)]",
            "#[cfg_attr(not(verus_keep_ghost), cfg(test))]",
            "#[cfg_attr(test, derive(Debug, PartialEq, Eq))]",
            "#[cfg_attr(not(verus_keep_ghost), derive(Debug, PartialEq, Eq), cfg(test))]",
            "#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]",
        ] {
            let result = parse(&format!("{derives} {attr}"), "");
            if !matches!(result, Err(error) if error.contains("conditional enum domains")) {
                return Err(format!(
                    "missing conditional enum diagnostic for {name}: {attr}"
                ));
            }
        }
        if !matches!(parse("", derives), Err(error) if error.contains("variant")) {
            return Err(format!("missing variant diagnostic for {name}"));
        }
    }
    Ok(())
}
