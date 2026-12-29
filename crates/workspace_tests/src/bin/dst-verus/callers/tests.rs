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
