mod effect_sites;
mod replay_owners;
use super::manifest::{assign, fingerprint, mutators, parse as rows, validate, verify};
use super::scan::{mutating, refuse_macro};
use super::{effect::writes_shared_state, executed::Executed};

#[test]
fn macro_refusal_pins_mut_detection() -> TestResult {
    for (source, refused) in [
        ("m!(fn f(x: &mut u8) {})", true),
        ("m!(fn f(x: &u8) {})", false),
        ("m!(fn mutate(x: &u8) {})", false),
    ] {
        let invocation = syn::parse_str(source)?;
        let rejected = refuse_macro("p", &[], &invocation).is_err();
        check(rejected == refused, source)?;
    }
    Ok(())
}

fn ids(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|&(id, name)| (id.into(), name.into()))
        .collect()
}

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn check(condition: bool, message: &str) -> TestResult {
    condition.then_some(()).ok_or_else(|| message.into())
}

fn rejection<T>(result: Result<T, String>) -> Result<String, String> {
    result.err().ok_or_else(|| "expected rejection".to_owned())
}

#[test]
fn production_mutator_without_a_row_fails_closed() -> TestResult {
    let rows = rows("a/\tbound\tDriveBudget\tt\t-\t1\t-\n")?;
    let ids = ids(&[("a/x.rs::f", "f"), ("b/y.rs::g", "g")]);
    let error = rejection(assign(&rows, &ids))?;
    check(error.contains("b/y.rs::g"), &error)?;
    check(!error.contains("a/x.rs::f"), &error)
}

#[test]
fn named_rows_beat_paths_and_longest_path_beats_shorter() -> TestResult {
    let rows = rows(
        "a/\tbound\tM\tt\t-\t0\t-\na/deep/\tbound\tM\tt\t-\t0\t-\nname:fmt\texcluded\t-\t-\tr\t0\t-\n",
    )?;
    let ids = ids(&[
        ("a/deep/x.rs::T::fmt", "fmt"),
        ("a/deep/x.rs::run", "run"),
        ("a/y.rs::run", "run"),
    ]);
    let assigned = assign(&rows, &ids)?;
    let expected = [
        ["a/y.rs::run"],
        ["a/deep/x.rs::run"],
        ["a/deep/x.rs::T::fmt"],
    ];
    let message = format!("wrong assignment: {assigned:?}");
    check(assigned == expected, &message)
}

#[test]
fn file_rows_do_not_cover_sibling_files_with_the_same_prefix() -> TestResult {
    let rows = rows("a/x.rs\tbound\tM\tt\t-\t0\t-\n")?;
    let ids = ids(&[
        ("a/x.rs::f", "f"),
        ("a/x.rs.bak::f", "f"),
        ("a/xy.rs::f", "f"),
    ]);
    let error = rejection(assign(&rows, &ids))?;
    check(error.starts_with("2 production state mutators"), &error)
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
fn manifest_drift_and_stale_rows_are_rejected() -> TestResult {
    let ids = ids(&[("a/x.rs::f", "f"), ("a/x.rs::g", "g")]);
    let current = fingerprint(&["a/x.rs::f", "a/x.rs::g"]);
    let exact = rows(&format!("a/\tbound\tM\tt\t-\t2\t{current}\n"))?;
    verify(&exact, &assign(&exact, &ids)?)?;

    let grown = rows(&format!("a/\tbound\tM\tt\t-\t1\t{current}\n"))?;
    let error = rejection(verify(&grown, &assign(&grown, &ids)?))?;
    check(error.contains("drifted"), &error)?;
    let swapped = rows("a/\tbound\tM\tt\t-\t2\t0000000000000000\n")?;
    rejection(verify(&swapped, &assign(&swapped, &ids)?))?;
    let stale = rows(&format!(
        "a/\tbound\tM\tt\t-\t2\t{current}\nz/\tbound\tM\tt\t-\t0\t{}\n",
        fingerprint(&[])
    ))?;
    let error = rejection(verify(&stale, &assign(&stale, &ids)?))?;
    check(error.contains("matches no production"), &error)
}

#[test]
fn rows_must_name_a_real_model_and_a_required_replay() -> TestResult {
    let root = crate::runner::root();
    let known = rows("a/\tbound\tDriveBudget\treplay\t-\t1\t-\n")?;
    validate(root, &known, "replay\n")?;
    let error = rejection(validate(root, &known, "other\n"))?;
    check(error.contains("not a required replay"), &error)?;
    let ghost = rows("a/\tbound\tNoSuchModel\treplay\t-\t1\t-\n")?;
    let error = rejection(validate(root, &ghost, "replay\n"))?;
    check(error.contains("unknown model"), &error)?;
    for text in [
        "a/\texcluded\t-\t-\t-\t1\t-\n",
        "a/\texcluded\tDriveBudget\t-\treason\t1\t-\n",
    ] {
        rejection(validate(root, &rows(text)?, ""))?;
    }
    Ok(())
}

#[test]
fn mutating_signatures_include_receivers_and_named_mutable_borrows() -> TestResult {
    for (source, expected) in [
        ("fn f(state: &mut State) {}", true),
        ("fn f(state: &State) {}", false),
        ("fn f(state: State) {}", false),
        ("fn f(_: &mut State) {}", false),
    ] {
        let item: syn::ItemFn = syn::parse_str(source)?;
        check(mutating(&item.sig) == expected, source)?;
    }
    let method: syn::ImplItemFn = syn::parse_str("fn f(&mut self) {}")?;
    check(mutating(&method.sig), "missed mutable receiver")?;
    let shared: syn::ImplItemFn = syn::parse_str("fn f(&self) {}")?;
    check(!mutating(&shared.sig), "counted shared receiver")
}

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

#[test]
fn a_bound_row_needs_a_function_that_its_replay_was_seen_to_run() -> TestResult {
    let rows = rows("a/\tbound\tDriveBudget\treplay\t-\t2\t-\nb/\tuncovered\t-\t-\twhy\t1\t-\n")?;
    let ids = ids(&[("a/x.rs::f", "f"), ("a/x.rs::g", "g"), ("b/y.rs::h", "h")]);
    let assigned = assign(&rows, &ids)?;
    for (ledger, accepted) in [
        ("replay\ta/x.rs::f\n", true),
        ("", false),
        ("other\ta/x.rs::f\n", false),
        ("replay\ta/x.rs::f\nreplay\tb/y.rs::h\n", false),
        ("replay\ta/x.rs::f\nreplay\ta/x.rs::gone\n", false),
    ] {
        let text = format!("measured\t{COMMIT}\n{ledger}");
        let executed = Executed::parse(&text)?;
        let accepted_ledger = executed.verify(&rows, &assigned).is_ok();
        check(accepted_ledger == accepted, ledger)?;
        if accepted {
            check(executed.ran("replay", "a/x.rs::f"), "missing f")?;
            check(!executed.ran("replay", "a/x.rs::g"), "unexpected g")?;
        }
    }
    Ok(())
}

#[test]
fn an_unmeasured_row_names_a_model_and_covers_nothing() -> TestResult {
    let text = "vb_a/x.rs\tunmeasured\tScalarDrive\treplay\t-\t1\t0";
    let rows = rows(text)?;
    let assigned = vec![vec!["vb_a/x.rs::f"]];
    let unmeasured = rows.iter().all(|row| row.is_unmeasured() && !row.bound());
    check(unmeasured, "wrong unmeasured row status")?;
    let ledger = format!("measured\t{COMMIT}\n");
    Executed::parse(&ledger)?.verify(&rows, &assigned)?;
    let ledger = format!("{ledger}replay\tvb_a/x.rs::f\n");
    let some = Executed::parse(&ledger)?;
    rejection(some.verify(&rows, &assigned))?;
    Ok(())
}

#[test]
fn a_ledger_names_its_commit_and_repeats_nothing() {
    assert!(Executed::parse("replay\ta/x.rs::f\n").is_err());
    assert!(Executed::parse("measured\tmain\n").is_err());
    let twice = format!("measured\t{COMMIT}\nreplay\tf\nreplay\tf\n");
    assert!(Executed::parse(&twice).is_err());
}

#[test]
fn an_uncovered_row_needs_a_reason_and_names_no_model() -> TestResult {
    let root = crate::runner::root();
    let honest = rows("a/\tuncovered\t-\t-\tno model of leases\t1\t-\n")?;
    validate(root, &honest, "")?;
    for text in [
        "a/\tuncovered\t-\t-\t-\t1\t-\n",
        "a/\tuncovered\tDriveBudget\t-\twhy\t1\t-\n",
        "a/\tuncovered\t-\treplay\twhy\t1\t-\n",
    ] {
        check(validate(root, &rows(text)?, "replay\n").is_err(), text)?;
    }
    Ok(())
}

#[test]
fn writes_through_a_shared_borrow_are_seen() -> TestResult {
    let shared = |source: &str| -> syn::Result<bool> {
        let method: syn::ImplItemFn = syn::parse_str(source)?;
        Ok(writes_shared_state(&method.sig, &method.block))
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
        check(shared(source)?, source)?;
    }
    for source in [
        "fn read(&self) -> u64 { self.total.load(Relaxed) }",
        "fn names(&self) -> Vec<u8> { let mut out = Map::new(); out.insert(1, 2); out }",
        "fn take(self) { self.items.insert(1); }",
    ] {
        check(!shared(source)?, source)?;
    }
    Ok(())
}

/// Each of these writes durable or shared state without `&mut` in its signature.
/// A wrapper that only calls one of them is not listed: the write is here.
#[test]
fn known_shared_writers_are_in_the_census() -> TestResult {
    let found = mutators(crate::runner::root())?;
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
        let prefix = format!("{file}::");
        let present = found
            .iter()
            .any(|(id, f)| f == name && id.starts_with(&prefix));
        check(present, &format!("{file} {name}"))?;
    }
    Ok(())
}
