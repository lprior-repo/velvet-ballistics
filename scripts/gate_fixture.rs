//! Runs a gate over small source trees that hold a planted violation, or something
//! that looks like one and must not be reported.
use std::fs;
use std::path::Path;

pub(crate) struct Case {
    pub(crate) label: &'static str,
    pub(crate) files: &'static [(&'static str, &'static str)],
    pub(crate) findings: &'static [&'static str],
}

/// The trees lie below a directory called `test`, which must not exempt anything.
pub(crate) fn run(
    gate: &str,
    cases: &[Case],
    scan: fn(&Path) -> Result<Vec<String>, String>,
) -> bool {
    let temporary = std::env::temp_dir().join(format!("{gate}-{}", std::process::id()));
    let passed = cases.iter().fold(true, |all, case| {
        let root = temporary.join(case.label).join("test/repo");
        let actual = write(&root, case.files).and_then(|()| scan(&root));
        let passed = actual.as_ref().is_ok_and(|found| found == case.findings);
        if !passed {
            eprintln!(
                "SelfTest:{}: FAIL expected={:?} actual={actual:?}",
                case.label, case.findings
            );
        }
        passed && all
    });
    let empty = temporary.join("empty");
    let refused = write(&empty, &[("crates/a/Cargo.toml", "")])
        .and_then(|()| scan(&empty))
        .is_err();
    if !refused {
        eprintln!("SelfTest:empty: FAIL a tree without sources passed");
    }
    let removed = fs::remove_dir_all(&temporary).is_ok();
    passed && refused && removed
}

fn write(root: &Path, files: &[(&str, &str)]) -> Result<(), String> {
    files.iter().try_for_each(|(name, text)| {
        let path = root.join(name);
        let directory = path.parent().map_or(root, |parent| parent);
        fs::create_dir_all(directory)
            .and_then(|()| fs::write(&path, text))
            .map_err(|error| format!("{}: {error}", path.display()))
    })
}
