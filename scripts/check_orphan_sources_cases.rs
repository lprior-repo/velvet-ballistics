use super::gate_fixture::{self, Case};
use super::orphans;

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
            "crates/a/src/c/d.rs", "crates/a/src/c.rs", "crates/a/tests/props/one.rs",
        ],
    ),
];

pub(crate) fn run() -> bool {
    gate_fixture::run("orphan-sources", CASES, orphans)
}
