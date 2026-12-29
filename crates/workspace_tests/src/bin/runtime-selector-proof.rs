#![forbid(unsafe_code)]

#[path = "runtime-selector-proof/manifest.rs"]
mod manifest;
#[path = "runtime-selector-proof/reviewed.rs"]
mod reviewed;
use manifest::check_manifest;
use std::fs;
use std::io::Write;
use std::path::Path;
use syn::buffer::Cursor;
use syn::parse::{ParseStream, Parser};
use syn::{Attribute, Expr, Item, Lit, Meta, Token, punctuated::Punctuated};

const RUNTIME: &str = "crates/vb_runtime";
const SELECTORS: &[&str] = &[
    "kani-admission-store",
    "kani-capability-harnesses",
    "kani-engine-yaml-admission",
    "kani-shard-command-queue",
    "kani-trace-ring",
    "kani-vt2f-runtime-facade",
    "kani-vt2f-shard-lower-semantics",
    "kani-yaml-e2e-admission-matrix",
    "kani-sxkz6-shard-for-run",
    "kani-sxkz6-answer-ask",
    "kani-sxkz6-list-events",
    "kani-sxkz6-take-inspect",
    "kani-sxkz6-capture-timer",
    "kani-sxkz6-timer-fired",
    "kani-vb-4969v-runtime-a3",
    "kani-vb-4969v-aggregate-invariant",
    "vb-y9d3v-attempt-fence",
    "vb-y9d3v-flux-refinements",
];

fn main() -> Result<(), String> {
    let root = Path::new(RUNTIME);
    let manifest = fs::read_to_string(root.join("Cargo.toml")).map_err(|e| e.to_string())?;
    check_manifest(&manifest)?;
    let crates = fs::read_dir("crates").map_err(|e| e.to_string())?;
    let mut manifests = vec![
        Path::new("Cargo.toml").to_owned(),
        Path::new("fuzz/Cargo.toml").to_owned(),
    ];
    for entry in crates {
        let path = entry.map_err(|e| e.to_string())?.path().join("Cargo.toml");
        if path != root.join("Cargo.toml") && path.try_exists().map_err(|e| e.to_string())? {
            manifests.push(path);
        }
    }
    for path in manifests {
        let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let doc: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
        let normalized = toml::to_string(&doc).map_err(|e| e.to_string())?;
        if SELECTORS
            .iter()
            .any(|selector| normalized.contains(selector))
        {
            return Err(format!(
                "unreviewed runtime selector edge in {}",
                path.display()
            ));
        }
    }
    if root
        .join("build.rs")
        .try_exists()
        .map_err(|e| e.to_string())?
    {
        return Err("vb_runtime build script invalidates feature equivalence".into());
    }
    let mut files = 0usize;
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            let path = entry.path();
            if kind.is_symlink() {
                return Err(format!("unreviewed symlink {}", path.display()));
            }
            if kind.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let source = fs::read_to_string(&path).map_err(|e| e.to_string())?;
                check_file(path.strip_prefix(root).map_err(|e| e.to_string())?, &source)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                files = files.saturating_add(1);
            }
        }
    }
    if files == 0 || !root.join("src/lib.rs").is_file() {
        return Err("missing vb_runtime sources".into());
    }
    writeln!(
        std::io::stdout().lock(),
        "{} verifier selectors, {files} Rust files: no normal-build verifier selector edges",
        SELECTORS.len()
    )
    .map_err(|err| err.to_string())
}

fn feature_tokens(mut cursor: Cursor<'_>, mut ask: bool) -> syn::Result<usize> {
    let mut count = 0usize;
    let mut stack = Vec::new();
    loop {
        if let Some((inner, _, _, rest)) = cursor.any_group() {
            stack.push(rest);
            cursor = inner;
        } else if let Some((ident, rest)) = cursor.ident() {
            if ident == "feature" || ident == "r#feature" {
                count = count.saturating_add(1);
            }
            if let Some((bang, args)) = rest.punct()
                && bang.as_char() == '!'
                && matches!(ident.to_string().as_str(), "env" | "option_env" | "include")
            {
                let arg = args
                    .any_group()
                    .and_then(|(inner, _, _, _)| inner.literal())
                    .filter(|(_, end)| end.eof())
                    .and_then(|(lit, _)| syn::parse_str::<syn::LitStr>(&lit.to_string()).ok());
                let allowed = arg.is_some_and(|lit| {
                    let name = lit.value();
                    if ident == "include" && ask && name == reviewed::ASK_INCLUDE {
                        ask = false;
                        true
                    } else if ident == "include" {
                        name.ends_with(".rs")
                            && Path::new(&name)
                                .components()
                                .all(|c| matches!(c, std::path::Component::Normal(_)))
                    } else {
                        name == "CARGO_MANIFEST_DIR"
                    }
                });
                if !allowed {
                    return Err(syn::Error::new(
                        ident.span(),
                        "unreviewed environment or source inclusion",
                    ));
                }
            }
            cursor = rest;
        } else if let Some((_, rest)) = cursor.token_tree() {
            cursor = rest;
        } else if let Some(rest) = stack.pop() {
            cursor = rest;
        } else {
            return Ok(count);
        }
    }
}

fn selector(meta: &Meta) -> bool {
    matches!(meta, Meta::NameValue(pair) if pair.path.is_ident("feature")
        && matches!(&pair.value, Expr::Lit(expr) if matches!(&expr.lit, Lit::Str(value) if SELECTORS.contains(&value.value().as_str()))))
}

fn verifier(meta: &Meta) -> bool {
    meta.path().is_ident("kani") || meta.path().is_ident("flux")
}

fn guards(attrs: &[Attribute], inherited: bool) -> (bool, usize) {
    let cfgs: Vec<Meta> = attrs
        .iter()
        .filter(|a| a.path().is_ident("cfg"))
        .filter_map(|a| a.parse_args().ok())
        .collect();
    let guarded = inherited
        || cfgs
            .iter()
            .any(|m| matches!(m, Meta::Path(_)) && verifier(m));
    let used = cfgs
        .iter()
        .filter(|meta| {
            if guarded && selector(meta) {
                return true;
            }
            let Meta::List(all) = meta else { return false };
            all.path.is_ident("all")
                && all
                    .parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
                    .is_ok_and(|args| {
                        args.len() == 2
                            && args
                                .iter()
                                .any(|m| matches!(m, Meta::Path(_)) && verifier(m))
                            && args.iter().any(selector)
                    })
        })
        .count();
    (guarded, used)
}

#[cfg(test)]
fn check_source(source: &str) -> Result<(), String> {
    check_file(Path::new("src/lib.rs"), source)
}

fn check_file(path: &Path, source: &str) -> Result<(), String> {
    let ask = reviewed::ask_include(path, source)?;
    let tokens = (|input: ParseStream<'_>| {
        let count = feature_tokens(input.cursor(), ask)?;
        while !input.is_empty() {
            input.step(|cursor| {
                cursor
                    .token_tree()
                    .map(|(_, rest)| ((), rest))
                    .ok_or_else(|| cursor.error("invalid token"))
            })?;
        }
        Ok(count)
    })
    .parse_str(source)
    .map_err(|e| e.to_string())?;
    if tokens == 0 {
        return Ok(());
    }
    let file = syn::parse_file(source).map_err(|e| e.to_string())?;
    let (guarded, mut proven) = guards(&file.attrs, false);
    proven = proven.saturating_add(reviewed::sites(path, &file));
    let mut modules = vec![(&file.items, guarded)];
    while let Some((items, parent)) = modules.pop() {
        for item in items {
            if let Item::Mod(module) = item {
                let (child, count) = guards(&module.attrs, parent);
                proven = proven.saturating_add(count);
                if let Some((_, nested)) = &module.content {
                    modules.push((nested, child));
                }
            }
        }
    }
    if proven != tokens {
        return Err(format!(
            "{tokens} feature uses, only {proven} verifier-guarded or reviewed test sites"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifier_must_dominate_every_feature_use() -> Result<(), String> {
        check_source(r#"#[cfg(kani)] mod outer { #[cfg(feature="kani-trace-ring")] mod inner; }"#)?;
        check_source(r#"#[cfg(all(flux, feature="vb-y9d3v-flux-refinements"))] mod inner;"#)?;
        for source in [
            r#"#[cfg(any(kani, feature="kani-trace-ring"))] mod inner;"#,
            r#"#[cfg(not(kani))] mod outer { #[cfg(feature="kani-trace-ring")] mod inner; }"#,
            r#"#[cfg_attr(feature="kani-trace-ring",inline)] fn f(){}"#,
            r#"macro_rules! m { () => { cfg!(feature="kani-\x74race-ring") } }"#,
            r#"const X: &str = env!(concat!("CARGO_", "FEATURE_KANI_TRACE_RING"));"#,
        ] {
            velvet_ballistics_workspace_tests::ensure!(check_source(source).is_err(), "{source}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "runtime-selector-proof/manifest_tests.rs"]
mod manifest_tests;

#[cfg(test)]
#[path = "runtime-selector-proof/source_tests.rs"]
mod source_tests;
