use super::gate_fixture::{self, Case};
use super::{orphans, unexplained};

const MANIFEST: (&str, &str) = (
    "crates/a/Cargo.toml",
    "[package]\nname = \"a\"\n[[test]]\nname = \"deep\"\npath = \"tests/deep/run.rs\"\n",
);

const fn case(
    label: &'static str,
    files: &'static [(&'static str, &'static str)],
    findings: &'static [&'static str],
) -> Case {
    Case {
        label,
        files,
        findings,
    }
}

const CASES: &[Case] = &[
    case(
        "condition-that-never-holds",
        &[
            MANIFEST,
            ("crates/a/src/lib.rs", ""),
            (
                "crates/a/tests/red.rs",
                "#![cfg(any())]\n#[test]\nfn never_runs() {}",
            ),
        ],
        &["crates/a/tests/red.rs: cfg(any()) holds in no build"],
    ),
    case(
        "reached",
        &[
            MANIFEST,
            (
                "crates/a/src/lib.rs",
                "#[cfg(test)]\nmod t { include!(\"parts/one.rs\"); }\nmod b;",
            ),
            ("crates/a/src/parts/one.rs", ""),
            (
                "crates/a/src/b.rs",
                "#[cfg(kani)] #[path = \"../proofs/k.rs\"] mod k;",
            ),
            ("crates/a/proofs/k.rs", ""),
            ("crates/a/tests/whole.rs", ""),
            ("crates/a/tests/deep/run.rs", ""),
            ("crates/a/tests/ui/broken.rs", "not rust"),
        ],
        &[],
    ),
    case(
        "undeclared-module",
        &[
            MANIFEST,
            ("crates/a/src/lib.rs", "mod b;"),
            ("crates/a/src/b.rs", ""),
            ("crates/a/src/b/tests.rs", "#[test]\nfn never_runs() {}"),
        ],
        &["crates/a/src/b/tests.rs"],
    ),
    case(
        "test-below-a-directory",
        &[
            MANIFEST,
            ("crates/a/src/lib.rs", "// mod c;"),
            ("crates/a/tests/props/one.rs", ""),
            ("crates/a/src/c.rs", "mod d;"),
            ("crates/a/src/c/d.rs", ""),
        ],
        &[
            "crates/a/src/c/d.rs",
            "crates/a/src/c.rs",
            "crates/a/tests/props/one.rs",
        ],
    ),
];

pub(crate) fn run() -> bool {
    let list = |found: &[&str]| {
        found
            .iter()
            .map(|path| (*path).to_owned())
            .collect::<Vec<_>>()
    };
    let row = "a.rs|a reason";
    let explained = unexplained(list(&["a.rs", "b.rs"]), row) == Ok(list(&["b.rs"]))
        && unexplained(Vec::new(), row).is_ok_and(|unused| unused.len() == 1)
        && unexplained(Vec::new(), "a.rs|").is_err();
    if !explained {
        eprintln!("SelfTest: FAIL the list of known orphans is not applied as it should be");
    }
    gate_fixture::run("orphan-sources", CASES, orphans) && explained
}
