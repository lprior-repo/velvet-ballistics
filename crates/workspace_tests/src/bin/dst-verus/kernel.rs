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

/// The file a module declaration always compiles, or nothing when the module is
/// inline or conditional. `plain` is where rustc looks without a `path`
/// attribute; the attribute counts from the file's own directory.
fn module_file(module: &ItemMod, directory: &Path, plain: &Path) -> Option<PathBuf> {
    if module.content.is_some() {
        return None;
    }
    match module.attrs.as_slice() {
        [] => Some(plain.join(format!("{}.rs", module.ident))),
        [attribute] => path_value(attribute).map(|path| directory.join(path)),
        _ => None,
    }
}

/// `mod name;` in `src/foo.rs` compiles `src/foo/name.rs`. In a crate root or a
/// `mod.rs` it compiles the file beside it.
fn plain_directory(user: &Path, directory: &Path, is_root: bool) -> PathBuf {
    match user.file_stem().and_then(|stem| stem.to_str()) {
        Some(stem) if !is_root && !["mod", "lib", "main"].contains(&stem) => directory.join(stem),
        _ => directory.to_path_buf(),
    }
}

/// A proof is about production only when both compile the same file.
pub(super) fn check(caller: &Path, proof_path: &Path, body: &Path) -> Check {
    let body = body.canonicalize()?;
    for (user, is_root) in [(caller, false), (proof_path, true)] {
        let directory = user.parent().ok_or("missing source directory")?;
        let plain = plain_directory(user, directory, is_root);
        let compiled = syn::parse_file(&fs::read_to_string(user)?)?
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Mod(module) => module_file(module, directory, &plain),
                _ => None,
            })
            .filter_map(|path| path.canonicalize().ok())
            .filter(|path| *path == body)
            .count();
        if compiled != 1 {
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

    /// `mod kernel;` in `src/foo.rs` compiles `src/foo/kernel.rs`, whatever lies beside it.
    #[test]
    fn a_module_file_binds_only_what_rustc_compiles() -> TestResult {
        for (kernel, attribute, expected) in [
            ("src/foo/kernel.rs", "", true),
            ("src/kernel.rs", "", false),
            ("src/kernel.rs", "#[path = \"kernel.rs\"] ", true),
        ] {
            let dir = tempfile::tempdir()?;
            let src = dir.path().join("src");
            fs::create_dir_all(src.join("foo"))?;
            for file in ["kernel.rs", "foo/kernel.rs"] {
                fs::write(src.join(file), "pub fn next() {}")?;
            }
            fs::write(src.join("foo.rs"), format!("{attribute}mod kernel;"))?;
            let proof = dir.path().join("proof.rs");
            fs::write(&proof, format!("#[path = \"{kernel}\"] mod kernel;"))?;
            let bound = check(&src.join("foo.rs"), &proof, &dir.path().join(kernel)).is_ok();
            if bound != expected {
                return Err(format!("{kernel} with {attribute:?}").into());
            }
        }
        Ok(())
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
