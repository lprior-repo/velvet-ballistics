use super::check_ignored_fallible_results_allow::{allowed, judge};
use super::gate_fixture::{self, Case};
use super::{production_graph, rows};
use std::path::Path;

const LIB: &str = "crates/demo/src/lib.rs";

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
        "propagated",
        &[(
            LIB,
            "pub fn clean() -> Result<(), ()> { fallible_result()?; Ok(()) }",
        )],
        &[],
    ),
    case(
        "bare",
        &[(LIB, "pub fn bare() { fallible_result(); }")],
        &["DISCARD-001:1"],
    ),
    case(
        "let-underscore",
        &[(LIB, "pub fn f() { let _ = fallible_result(); }")],
        &["DISCARD-002:1"],
    ),
    case(
        "named-and-never-read",
        &[(
            LIB,
            "fn flush(&self) -> Result<(), E> {\n let _outcome = self.queue.flush_batch_durable(&self.journal);\n Ok(())\n}",
        )],
        &["DISCARD-002:2"],
    ),
    case(
        "over-three-lines",
        &[(
            LIB,
            "fn f() {\n let _outcome =\n  self.queue\n  .append_strict(row);\n}",
        )],
        &["DISCARD-002:2"],
    ),
    case(
        "named-and-read",
        &[(
            LIB,
            "fn f() -> Result<(), E> { let _outcome = append(row); log(1); _outcome }\nfn g() { let _guard = append(row)?; }",
        )],
        &[],
    ),
    case(
        "ok-statement",
        &[(LIB, "pub fn f() { fallible_result().ok(); }")],
        &["DISCARD-003:1"],
    ),
    case(
        "ok-inside-an-expression",
        &[(
            LIB,
            "pub fn f(bytes: &[u8]) {\n let parsed = postcard::from_bytes::<u8>(bytes)\n  .ok()\n  .unwrap_or(0);\n}",
        )],
        &["DISCARD-003:3"],
    ),
    case(
        "swallowed",
        &[(
            LIB,
            "pub fn f(r: Result<(), ()>) { match r { Ok(()) | Err(_) => {} } }",
        )],
        &["DISCARD-004:1"],
    ),
    case(
        "swallowed-by-name",
        &[(
            LIB,
            "pub fn f() { match r { Ok(()) => g(), Err(_error) => (), } }",
        )],
        &["DISCARD-004:1"],
    ),
    case(
        "dropped",
        &[(LIB, "pub fn f() { drop(write_result()); }")],
        &["DISCARD-005:1"],
    ),
    case(
        "lint-off",
        &[(LIB, "#[allow(unused_must_use)] pub fn f() {}")],
        &["DISCARD-006:1"],
    ),
    case(
        "test-code",
        &[
            (LIB, "#[cfg(test)]\nmod tests;\nfn f() { let _ = send(1); }"),
            ("crates/demo/src/tests.rs", "fn f() { let _ = send(1); }"),
        ],
        &["DISCARD-002:3"],
    ),
];

fn scan(root: &Path) -> Result<Vec<String>, String> {
    let graph = production_graph::load(root)?;
    Ok(rows(&graph)
        .iter()
        .map(|[_, class, line, _]| format!("{class}:{line}"))
        .collect())
}

pub(crate) fn run() -> bool {
    gate_fixture::run("ignored-fallible", CASES, scan) && exceptions()
}

fn exceptions() -> bool {
    let row =
        "crates/demo/src/lib.rs|DISCARD-001|owner=a|expiry=2026-12-31|follow_up=vb-a|reason=b";
    let found = [["crates/demo/src/lib.rs", "DISCARD-001", "1", "f();"].map(str::to_owned)];
    let open = |findings: &[[String; 4]]| allowed(row).map(|list| judge(findings, &list).1.len());
    let refused = ["|ALL|", "|DISCARD-*|"].iter().all(|class| {
        let broad = row
            .replace("|DISCARD-001|", class)
            .replace("lib.rs", "*.rs");
        allowed(&broad).is_err()
    });
    let incomplete = allowed(&row.replace("|expiry=2026-12-31", "")).is_err();
    let passed = open(&found) == Ok(0) && open(&[]) == Ok(1) && refused && incomplete;
    if !passed {
        eprintln!("SelfTest: FAIL the exceptions are not judged as they should be");
    }
    passed
}
