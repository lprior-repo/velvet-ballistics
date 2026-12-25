use super::Check;
use std::{
    fs,
    path::{Path, PathBuf},
};
use syn::{Attribute, Expr, ExprLit, Item, ItemMod, Lit, Meta};

fn path_value(attribute: &Attribute) -> Option<String> {
    match &attribute.meta {
        Meta::NameValue(pair) if pair.path.is_ident("path") => match &pair.value {
            Expr::Lit(ExprLit {
                lit: Lit::Str(text),
                ..
            }) => Some(text.value()),
            _ => None,
        },
        _ => None,
    }
}

/// The file an unconditional `mod name;` compiles, or nothing when the module is
/// inline, conditional, or declared more than once.
fn module_file(source: &str, directory: &Path, name: &str) -> syn::Result<Option<PathBuf>> {
    let file = syn::parse_file(source)?;
    let modules: Vec<&ItemMod> = file
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Mod(module) if module.ident == name => Some(module),
            _ => None,
        })
        .collect();
    Ok(match modules.as_slice() {
        [module] if module.content.is_none() => match module.attrs.as_slice() {
            [] => Some(directory.join(format!("{name}.rs"))),
            [attribute] => path_value(attribute).map(|path| directory.join(path)),
            _ => None,
        },
        _ => None,
    })
}

/// A proof is about production only when both compile the same file.
pub(super) fn check(caller: &Path, proof_path: &Path, body: &Path) -> Check {
    let name = body
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or("invalid kernel path")?;
    let body = body.canonicalize()?;
    for user in [caller, proof_path] {
        let directory = user.parent().ok_or("missing source directory")?;
        let nested = user.file_stem().map(|stem| directory.join(stem));
        let source = fs::read_to_string(user)?;
        let found = module_file(&source, directory, name)?
            .into_iter()
            .chain(match nested {
                Some(nested) => module_file(&source, &nested, name)?,
                None => None,
            })
            .filter_map(|path| path.canonicalize().ok())
            .any(|path| path == body);
        if !found {
            return Err(format!(
                "ERROR: {} does not compile kernel {}",
                user.display(),
                body.display()
            )
            .into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::check;
    use std::fs;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn verdict(caller: &str, proof: &str) -> Result<bool, Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let src = dir.path().join("src");
        fs::create_dir_all(src.join("copy"))?;
        fs::write(src.join("kernel.rs"), "pub fn next() {}")?;
        fs::write(src.join("copy/kernel.rs"), "pub fn next() {}")?;
        fs::write(src.join("mod.rs"), caller)?;
        fs::write(dir.path().join("proof.rs"), proof)?;
        Ok(check(
            &src.join("mod.rs"),
            &dir.path().join("proof.rs"),
            &src.join("kernel.rs"),
        )
        .is_ok())
    }

    #[test]
    fn only_a_shared_unconditional_module_binds_a_proof() -> TestResult {
        let bound = "#[path = \"src/kernel.rs\"] mod kernel;";
        for (caller, proof, expected) in [
            ("mod kernel;", bound, true),
            ("#[path = \"kernel.rs\"] mod kernel;", bound, true),
            ("#[path = \"copy/kernel.rs\"] mod kernel;", bound, false),
            ("#[cfg(test)] mod kernel;", bound, false),
            ("mod kernel { }", bound, false),
            ("", bound, false),
            (
                "mod kernel;",
                "#[path = \"src/copy/kernel.rs\"] mod kernel;",
                false,
            ),
            ("mod kernel;", "mod kernel { }", false),
        ] {
            if verdict(caller, proof)? != expected {
                return Err(format!("{caller:?} with {proof:?}").into());
            }
        }
        Ok(())
    }
}
