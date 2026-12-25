use super::manifest::{Row, assign, fingerprint, parse, validate, verify};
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
