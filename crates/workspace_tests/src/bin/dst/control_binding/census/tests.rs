use super::effect::writes_shared_state;
use super::executed::Executed;
use super::manifest::{Row, assign, fingerprint, mutators, parse, validate, verify};
use super::scan::{mutating, refuse_macro};

#[test]
fn macro_refusal_pins_mut_detection() {
    let with_mut: syn::Macro = syn::parse_str("m!(fn f(x: &mut u8) {})").expect("macro");
    assert!(refuse_macro("p", &[], &with_mut).is_err());
    let without_mut: syn::Macro = syn::parse_str("m!(fn f(x: &u8) {})").expect("macro");
    assert!(refuse_macro("p", &[], &without_mut).is_ok());
    let mutate_word: syn::Macro = syn::parse_str("m!(fn mutate(x: &u8) {})").expect("macro");
    assert!(refuse_macro("p", &[], &mutate_word).is_ok());
}

fn ids(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(id, name)| ((*id).to_owned(), (*name).to_owned()))
        .collect()
}

fn rows(text: &str) -> Vec<Row> {
    parse(text).expect("rows")
}

#[test]
fn production_mutator_without_a_row_fails_closed() {
    let rows = rows("a/\tbound\tDriveBudget\tt\t-\t1\t-\n");
    let ids = ids(&[("a/x.rs::f", "f"), ("b/y.rs::g", "g")]);
    let error = assign(&rows, &ids).expect_err("unbound");
    assert!(error.contains("b/y.rs::g"), "{error}");
    assert!(!error.contains("a/x.rs::f"), "{error}");
}

#[test]
fn named_rows_beat_paths_and_longest_path_beats_shorter() {
    let rows = rows(
        "a/\tbound\tM\tt\t-\t0\t-\na/deep/\tbound\tM\tt\t-\t0\t-\nname:fmt\texcluded\t-\t-\tr\t0\t-\n",
    );
    let ids = ids(&[
        ("a/deep/x.rs::T::fmt", "fmt"),
        ("a/deep/x.rs::run", "run"),
        ("a/y.rs::run", "run"),
    ]);
    let assigned = assign(&rows, &ids).expect("assigned");
    assert_eq!(assigned[0], ["a/y.rs::run"]);
    assert_eq!(assigned[1], ["a/deep/x.rs::run"]);
    assert_eq!(assigned[2], ["a/deep/x.rs::T::fmt"]);
}

#[test]
fn file_rows_do_not_cover_sibling_files_with_the_same_prefix() {
    let rows = rows("a/x.rs\tbound\tM\tt\t-\t0\t-\n");
    let ids = ids(&[
        ("a/x.rs::f", "f"),
        ("a/x.rs.bak::f", "f"),
        ("a/xy.rs::f", "f"),
    ]);
    let error = assign(&rows, &ids).expect_err("siblings are unbound");
    assert!(error.starts_with("2 production state mutators"), "{error}");
}

#[test]
fn added_removed_or_renamed_mutators_change_the_fingerprint() {
    let original = fingerprint(&["a/x.rs::f", "a/x.rs::g"]);
    assert_ne!(original, fingerprint(&["a/x.rs::f"]));
    assert_ne!(original, fingerprint(&["a/x.rs::f", "a/x.rs::h"]));
    assert_ne!(
        original,
        fingerprint(&["a/x.rs::f", "a/x.rs::g", "a/x.rs::i"])
    );
    assert_eq!(original, fingerprint(&["a/x.rs::f", "a/x.rs::g"]));
}

#[test]
fn manifest_drift_and_stale_rows_are_rejected() {
    let ids = ids(&[("a/x.rs::f", "f"), ("a/x.rs::g", "g")]);
    let current = fingerprint(&["a/x.rs::f", "a/x.rs::g"]);
    let exact = rows(&format!("a/\tbound\tM\tt\t-\t2\t{current}\n"));
    let assigned = assign(&exact, &ids).expect("assigned");
    verify(&exact, &assigned).expect("exact");

    let grown = rows(&format!("a/\tbound\tM\tt\t-\t1\t{current}\n"));
    let assigned = assign(&grown, &ids).expect("assigned");
    assert!(
        verify(&grown, &assigned)
            .expect_err("count")
            .contains("drifted")
    );

    let swapped = rows("a/\tbound\tM\tt\t-\t2\t0000000000000000\n");
    let assigned = assign(&swapped, &ids).expect("assigned");
    assert!(verify(&swapped, &assigned).is_err());

    let stale = rows(&format!(
        "a/\tbound\tM\tt\t-\t2\t{current}\nz/\tbound\tM\tt\t-\t0\t{}\n",
        fingerprint(&[])
    ));
    let assigned = assign(&stale, &ids).expect("assigned");
    assert!(
        verify(&stale, &assigned)
            .expect_err("stale")
            .contains("matches no production")
    );
}

#[test]
fn rows_must_name_a_real_model_and_a_required_replay() {
    let root = crate::runner::root();
    let known = rows("a/\tbound\tDriveBudget\treplay\t-\t1\t-\n");
    validate(root, &known, "replay\n").expect("valid");
    let missing_test = validate(root, &known, "other\n").expect_err("test");
    assert!(
        missing_test.contains("not a required replay"),
        "{missing_test}"
    );
    let ghost = rows("a/\tbound\tNoSuchModel\treplay\t-\t1\t-\n");
    assert!(
        validate(root, &ghost, "replay\n")
            .expect_err("model")
            .contains("unknown model")
    );
    let unexplained = rows("a/\texcluded\t-\t-\t-\t1\t-\n");
    assert!(validate(root, &unexplained, "").is_err());
    let hybrid = rows("a/\texcluded\tDriveBudget\t-\treason\t1\t-\n");
    assert!(validate(root, &hybrid, "").is_err());
}

#[test]
fn mutating_signatures_include_receivers_and_named_mutable_borrows() {
    let parse = |source: &str| -> bool {
        let item: syn::ItemFn = syn::parse_str(source).expect("fn");
        mutating(&item.sig)
    };
    assert!(parse("fn f(state: &mut State) {}"));
    assert!(!parse("fn f(state: &State) {}"));
    assert!(!parse("fn f(state: State) {}"));
    assert!(!parse("fn f(_: &mut State) {}"));
    let method: syn::ImplItemFn = syn::parse_str("fn f(&mut self) {}").expect("method");
    assert!(mutating(&method.sig));
    let shared: syn::ImplItemFn = syn::parse_str("fn f(&self) {}").expect("method");
    assert!(!mutating(&shared.sig));
}

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

#[test]
fn a_bound_row_needs_a_function_that_its_replay_was_seen_to_run() {
    let rows = rows("a/\tbound\tDriveBudget\treplay\t-\t2\t-\nb/\tuncovered\t-\t-\twhy\t1\t-\n");
    let ids = ids(&[("a/x.rs::f", "f"), ("a/x.rs::g", "g"), ("b/y.rs::h", "h")]);
    let assigned = assign(&rows, &ids).expect("assigned");
    for (ledger, accepted) in [
        ("replay\ta/x.rs::f\n", true),
        ("", false),
        ("other\ta/x.rs::f\n", false),
        ("replay\ta/x.rs::f\nreplay\tb/y.rs::h\n", false),
        ("replay\ta/x.rs::f\nreplay\ta/x.rs::gone\n", false),
    ] {
        let text = format!("measured\t{COMMIT}\n{ledger}");
        let executed = Executed::parse(&text).expect("ledger");
        assert_eq!(
            executed.verify(&rows, &assigned).is_ok(),
            accepted,
            "{ledger}"
        );
    }
    let text = format!("measured\t{COMMIT}\nreplay\ta/x.rs::f\n");
    let executed = Executed::parse(&text).expect("ledger");
    assert!(executed.ran("replay", "a/x.rs::f"));
    assert!(!executed.ran("replay", "a/x.rs::g"));
}

#[test]
fn an_unmeasured_row_names_a_model_and_covers_nothing() {
    let text = "vb_a/x.rs\tunmeasured\tScalarDrive\treplay\t-\t1\t0";
    let rows = rows(text);
    let assigned = vec![vec!["vb_a/x.rs::f"]];
    assert!(rows.iter().all(|row| row.is_unmeasured() && !row.bound()));
    let ledger = format!("measured\t{COMMIT}\n");
    let none = Executed::parse(&ledger).expect("ledger");
    assert_eq!(none.verify(&rows, &assigned), Ok(()));
    let ledger = format!("{ledger}replay\tvb_a/x.rs::f\n");
    let some = Executed::parse(&ledger).expect("ledger");
    assert!(some.verify(&rows, &assigned).is_err());
}

#[test]
fn a_ledger_names_its_commit_and_repeats_nothing() {
    assert!(Executed::parse("replay\ta/x.rs::f\n").is_err());
    assert!(Executed::parse("measured\tmain\n").is_err());
    let twice = format!("measured\t{COMMIT}\nreplay\tf\nreplay\tf\n");
    assert!(Executed::parse(&twice).is_err());
}

#[test]
fn an_uncovered_row_needs_a_reason_and_names_no_model() {
    let root = crate::runner::root();
    let honest = rows("a/\tuncovered\t-\t-\tno model of leases\t1\t-\n");
    validate(root, &honest, "").expect("reason");
    for text in [
        "a/\tuncovered\t-\t-\t-\t1\t-\n",
        "a/\tuncovered\tDriveBudget\t-\twhy\t1\t-\n",
        "a/\tuncovered\t-\treplay\twhy\t1\t-\n",
    ] {
        assert!(validate(root, &rows(text), "replay\n").is_err(), "{text}");
    }
}

#[test]
fn writes_through_a_shared_borrow_are_seen() {
    let shared = |source: &str| -> bool {
        let method: syn::ImplItemFn = syn::parse_str(source).expect("method");
        writes_shared_state(&method.sig, &method.block)
    };
    for source in [
        "fn delete_events(&self, run: RunId) { self.events.remove(run); }",
        "fn put(&self, key: Key) { self.headers.insert(key, 1)?; }",
        "fn commit(self) { self.batch.commit() }",
        "fn commit_batch(journal: &Journal, batch: B) { journal.disk.commit_synced(batch)?; }",
        "fn persist_strict(&self) { self.disk.sync(&self.database)?; }",
        "fn close(&self) { let mut state = self.state.lock()?; state.shutdown = true; }",
        "fn count(&self) { self.total.fetch_add(1, Relaxed); }",
        "fn stage(batch: WriteBatch) { helper(batch) }",
        "fn submit(&self) { self.sender.try_send(command) }",
    ] {
        assert!(shared(source), "{source}");
    }
    for source in [
        "fn read(&self) -> u64 { self.total.load(Relaxed) }",
        "fn names(&self) -> Vec<u8> { let mut out = Map::new(); out.insert(1, 2); out }",
        "fn take(self) { self.items.insert(1); }",
    ] {
        assert!(!shared(source), "{source}");
    }
}

/// Each of these writes durable or shared state without `&mut` in its signature.
/// A wrapper that only calls one of them is not listed: the write is here.
#[test]
fn known_shared_writers_are_in_the_census() {
    let found = mutators(crate::runner::root()).expect("mutators");
    for (file, name) in [
        ("vb_storage/batch/commit.rs", "commit"),
        ("vb_storage/batch/commit.rs", "commit_locked"),
        ("vb_storage/journal/append/ops.rs", "append_strict"),
        ("vb_storage/journal/append/ops.rs", "append_strict_batch"),
        (
            "vb_storage/journal/append/ops.rs",
            "append_runtime_admission_batch",
        ),
        ("vb_storage/journal/internal.rs", "append_unfsynced"),
        ("vb_storage/journal/append.rs", "persist_strict"),
        (
            "vb_storage/journal/emergency_deny.rs",
            "activate_emergency_deny",
        ),
        ("vb_storage/journal/artifact_acceptance.rs", "commit_batch"),
        ("vb_storage/queue/writer.rs", "enqueue"),
        (
            "vb_storage/queue/writer/flush.rs",
            "flush_batch_with_durability",
        ),
        ("vb_storage/queue/writer/flush.rs", "commit_prepared"),
        (
            "vb_storage/queue/writer/group.rs",
            "enqueue_batch_with_inputs",
        ),
        ("vb_storage/queue/writer/shutdown.rs", "close_admission"),
        (
            "vb_storage/inputs/submission.rs",
            "commit_run_submission_validated",
        ),
        ("vb_storage/snapshots.rs", "put_snapshot"),
        ("vb_storage/headers.rs", "put_run_header"),
        ("vb_storage/indexes.rs", "put_status_index"),
        ("vb_storage/indexes.rs", "delete_action_index"),
        ("vb_storage/blobs.rs", "trim_blob"),
        ("vb_runtime/quota.rs", "reserve"),
        ("vb_runtime/quota.rs", "release"),
        ("vb_runtime/quota.rs", "set_limits"),
        (
            "vb_runtime/action_queue/queue.rs",
            "enqueue_with_backpressure_warning_outcome",
        ),
        ("vb_runtime/action_queue/queue.rs", "dequeue"),
        (
            "vb_runtime/journal/chunk_002.rs",
            "append_runtime_event_batch",
        ),
        ("vb_ipc/ingress.rs", "submit_to_sender"),
    ] {
        assert!(
            found
                .iter()
                .any(|(id, function)| function == name && id.starts_with(&format!("{file}::"))),
            "{file} {name}"
        );
    }
}
