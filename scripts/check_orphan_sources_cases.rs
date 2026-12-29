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
        "cargo-script-external-bin",
        &[
            MANIFEST,
            ("crates/a/src/lib.rs", ""),
            (
                "scripts/run.sh",
                "exec rustup run nightly cargo run --locked \\\n  --manifest-path scripts/tool/Cargo.toml",
            ),
            (
                "scripts/tool/Cargo.toml",
                "[package]\nname='tool'\n[[bin]]\nname='tool'\npath='../entry.rs'\n[[test]]\nname='tests'\npath='../unused.rs'",
            ),
            ("scripts/entry.rs", "mod helper;"),
            ("scripts/helper.rs", ""),
            ("scripts/unused.rs", ""),
            ("scripts/other/entry.rs", ""),
        ],
        &["scripts/other/entry.rs", "scripts/unused.rs"],
    ),
    case(
        "cargo-script-mere-mention",
        &[
            MANIFEST,
            ("crates/a/src/lib.rs", ""),
            (
                "scripts/run.sh",
                "# cargo run --manifest-path scripts/tool/Cargo.toml\necho cargo run --manifest-path scripts/tool/Cargo.toml",
            ),
            (
                "scripts/tool/Cargo.toml",
                "[package]\nname='tool'\n[[bin]]\nname='tool'\npath='../entry.rs'",
            ),
            ("scripts/entry.rs", ""),
        ],
        &["scripts/entry.rs"],
    ),
    case(
        "cargo-script-only-selected-bin",
        &[
            MANIFEST,
            ("crates/a/src/lib.rs", ""),
            (
                "scripts/run.sh",
                "# cargo run --manifest-path scripts/tool/Cargo.toml\necho cargo run --manifest-path scripts/tool/Cargo.toml\ncargo run --manifest-path scripts/tool/Cargo.toml\ncargo run --manifest-path scripts/tool/Cargo.toml --bin other",
            ),
            (
                "scripts/tool/Cargo.toml",
                "[package]\nname='tool'\n[[bin]]\nname='tool'\npath='../entry.rs'\n[[bin]]\nname='other'\npath='../other.rs'",
            ),
            ("scripts/entry.rs", "mod helper;"),
            ("scripts/helper.rs", ""),
            ("scripts/other.rs", ""),
        ],
        &["scripts/entry.rs", "scripts/helper.rs"],
    ),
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
    case(
        "conditions-that-never-hold",
        &[
            MANIFEST,
            ("crates/a/src/lib.rs", ""),
            ("crates/a/tests/a.rs", "#![cfg(false)]"),
            (
                "crates/a/tests/b.rs",
                "#[cfg(not(all()))]\n#[test]\nfn f() {}",
            ),
            ("crates/a/tests/c.rs", "#[cfg(any(any()))]\nmod m {}"),
            ("crates/a/tests/d.rs", "#[cfg(all(any(), test))]\nmod m {}"),
            (
                "crates/a/tests/e.rs",
                "#[cfg(any(any(), test))]\nmod m {}\n#[cfg(not(any()))]\nmod n {}\n#[cfg(all(unix, feature = \"x\"))]\nmod o {}",
            ),
        ],
        &[
            "crates/a/tests/a.rs: cfg(false) holds in no build",
            "crates/a/tests/b.rs: cfg(not(all())) holds in no build",
            "crates/a/tests/c.rs: cfg(any(any())) holds in no build",
            "crates/a/tests/d.rs: cfg(all(any(),test)) holds in no build",
        ],
    ),
    case(
        "tests-outside-test-builds",
        &[
            MANIFEST,
            (
                "crates/a/src/lib.rs",
                "#[cfg(not(test))]\nmod x_tests;\n#[cfg(not(test))]\nmod main_only;",
            ),
            ("crates/a/src/x_tests.rs", "#[test]\nfn never_runs() {}"),
            ("crates/a/src/main_only.rs", "fn f() {}"),
        ],
        &["crates/a/src/x_tests.rs"],
    ),
    case(
        "targets-not-discovered",
        &[
            (
                "crates/a/Cargo.toml",
                "[package]\nname = \"a\"\nautotests = false # all named\n[[test]]\nname = \"b\"\npath = \"tests/b.rs\"\n[[test]]\nname = \"named\"\n",
            ),
            ("crates/a/src/lib.rs", ""),
            ("crates/a/tests/b.rs", ""),
            ("crates/a/tests/named.rs", ""),
            ("crates/a/tests/c.rs", ""),
            ("crates/a/benches/d.rs", ""),
        ],
        &["crates/a/tests/c.rs"],
    ),
    case(
        "places-that-look-like-data",
        &[
            MANIFEST,
            ("crates/a/src/lib.rs", ""),
            ("crates/a/src/fixtures/f.rs", "fn f() {}"),
            ("crates/a/tests/ui/g.rs", "#[test]\nfn never_runs() {}"),
            (
                "crates/a/tests/old_tests.pending",
                "#[test]\nfn never_runs() {}",
            ),
            ("tests/h.rs", "#[test]\nfn never_runs() {}"),
        ],
        &[
            "crates/a/src/fixtures/f.rs",
            "crates/a/tests/old_tests.pending",
            "crates/a/tests/ui/g.rs",
            "tests/h.rs",
        ],
    ),
    case(
        "script-that-nothing-builds",
        &[
            MANIFEST,
            ("crates/a/src/lib.rs", ""),
            ("scripts/gate.sh", "rustc scripts/gate.rs -o gate"),
            ("scripts/gate.rs", "mod gate_cases;"),
            ("scripts/gate_cases.rs", ""),
            ("scripts/stray.rs", ""),
        ],
        &["scripts/stray.rs"],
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
