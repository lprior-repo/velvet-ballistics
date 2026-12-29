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
        "journal-wildcard-and-drop",
        &[(
            LIB,
            "fn f() {\n let _ = self.journal.put_blob(record);\n drop(journal.events_for_run(run));\n _ = journal.put_blob(record);\n}",
        )],
        &["DISCARD-002:2", "DISCARD-005:3", "DISCARD-002:4"],
    ),
    case(
        "nested-journal-discards",
        &[(
            LIB,
            r#"fn persist() -> Result<(), E> {
    if ready() {
        prepare();
        queue.flush_batch_durable(journal()?);
        journal.append_strict(row);
        { prepare(); queue.flush_batch_durable(&journal) };
        self.journal.put_blob(record).map_err(convert);
        match mode { A => journal.append(row), B => journal.commit() };
    }
    Ok(())
}"#,
        )],
        &[
            "DISCARD-001:4",
            "DISCARD-001:5",
            "DISCARD-001:6",
            "DISCARD-001:7",
            "DISCARD-001:8",
            "DISCARD-001:8",
        ],
    ),
    case(
        "nested-journal-handled",
        &[(
            LIB,
            r#"fn persist() -> Result<(), E> {
    if ready() {
        prepare();
        queue.flush_batch_durable(journal()?)?;
        journal.append_strict(row)?;
        report(queue.flush_batch_durable(&journal));
        entries.append(&mut other);
        self.journal.put_blob(record).map_err(convert)?;
        let _ = journal.events_for_run(run)?;
    }
    queue.flush_batch_durable(&journal)
}"#,
        )],
        &[],
    ),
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
        "discarded-journal-call",
        &[(
            LIB,
            "pub fn flush() { queue.flush_batch_durable(&journal); }",
        )],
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
        "question-mark-on-an-argument",
        &[(
            LIB,
            "fn f() -> Result<(), E> {\n let _ = q.append_strict(q.row()?);\n let _outcome = q.append_strict(q.row()?);\n let _pair = both(append(a), other()?);\n Ok(())\n}",
        )],
        &["DISCARD-002:2", "DISCARD-002:3", "DISCARD-002:4"],
    ),
    case(
        "question-mark-on-the-call",
        &[(
            LIB,
            "fn f() -> Result<(), E> {\n let _a = q.append(row)?;\n let _b = q.append(row).map_err(E::from)?;\n let _c = pick(append(row)?, 1);\n let _d = wrap(append::<A, B>(row))?;\n _ = append(q.row()?)?;\n Ok(())\n}",
        )],
        &[],
    ),
    case(
        "assigned-to-nothing",
        &[(
            LIB,
            "fn f() {\n _ = append(row);\n _ = q.append_strict(row);\n}",
        )],
        &["DISCARD-002:2", "DISCARD-002:3"],
    ),
    case(
        "empty-if-let",
        &[(
            LIB,
            "fn f() {\n if let Err(_) = append(row) {}\n if let Err(..) = append(row) { /* nothing */ }\n if let Err(_error) = append(row) { return; }\n}",
        )],
        &["DISCARD-004:2", "DISCARD-004:3", "DISCARD-004:4"],
    ),
    case(
        "asked-and-forgotten",
        &[(
            LIB,
            "fn f() {\n if append(row).is_err() {}\n if q.commit()\n  .is_ok() { () }\n if append(row).is_err() { return Ok(()); }\n}",
        )],
        &["DISCARD-004:2", "DISCARD-004:4", "DISCARD-004:5"],
    ),
    case(
        "wildcard-arm",
        &[(
            LIB,
            "fn f() {\n match append(row) { Ok(()) => done(), _ => {} }\n match append(row) { Ok(()) => done(), Err(E::Full) => wait(), _ => () }\n}",
        )],
        &["DISCARD-004:2", "DISCARD-004:3"],
    ),
    case(
        "error-reported-as-success",
        &[(
            LIB,
            "fn f() -> Result<(), E> {\n match g() { Ok(x) => h(x), Err(_) => return Ok(()), }\n match g() { Ok(x) => h(x), Err(..) => Ok(()) }\n match g() { Err(_) | Ok(()) => { return Ok(()); } }\n}",
        )],
        &["DISCARD-004:2", "DISCARD-004:3", "DISCARD-004:4"],
    ),
    case(
        "sync-discarded",
        &[(
            LIB,
            "fn f() {\n let _ = file.sync_all();\n file.sync_data().ok();\n if file.sync_all().is_err() {}\n}",
        )],
        &["DISCARD-002:2", "DISCARD-003:3", "DISCARD-004:4"],
    ),
    case(
        "error-handled",
        &[(
            LIB,
            "fn f() -> Result<(), E> {\n if append(row).is_err() { return Err(E); }\n let Err(_) = append(row) else { return Ok(()); };\n if let Err(_) = append(row) { return Err(E); }\n match append(row) { Ok(()) => (), _ => return Err(E) }\n match append(row) { Ok(true) => (), Err(error) => return Err(error), _ => () }\n match kind(row) { 1 => (), _ => () }\n select! { _ = q.recv() => stop() }\n match g() { Err(_) => Ok(None), Ok(x) => Ok(x) }\n}",
        )],
        &[],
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
    Ok(rows(&graph)?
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
