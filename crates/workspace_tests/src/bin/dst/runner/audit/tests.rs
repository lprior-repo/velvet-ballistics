use super::*;

#[test]
fn empty_selection_fails_closed() {
    assert!(selection_problem("running 0 tests\n\ntest result: ok. 0 passed").is_some());
    assert!(selection_problem("running 1 test\ntest a ... ok\n").is_none());
    assert!(selection_problem("running 2 tests\ntest a ... ok\nrunning 0 tests\n").is_some());
    assert!(selection_problem("test a ... ok\n").is_some(), "no header");
}

#[test]
fn ignored_reports_need_an_exact_allow_list_entry() {
    let allowed = ["queue::writer::crash_dst::child_flush"];
    assert_eq!(
        ignored_problem("test q::sentry ... ignored\n", &allowed),
        Some("test q::sentry was reported ignored and is not allow-listed".into())
    );
    assert!(ignored_problem("test q::sentry ... ignored, reason\n", &allowed).is_some());
    assert!(
        ignored_problem(
            "test queue::writer::crash_dst::child_flush ... ignored\n",
            &allowed
        )
        .is_none()
    );
    assert!(ignored_problem("test x::child_flush_extra ... ignored\n", &allowed).is_some());
    assert!(
        ignored_problem(
            "test a ... ok\ntest b has been running for over 60 seconds\n",
            &allowed
        )
        .is_none()
    );
}

#[test]
fn allow_list_names_only_the_storage_crash_tests() {
    assert_eq!(ALLOWED_IGNORED.len(), 3);
    for name in ALLOWED_IGNORED {
        assert!(name.contains("crash_dst"), "{name}");
    }
}

#[test]
fn required_names_match_whole_paths_or_boundary_suffixes_only() {
    assert!(path_matches("a::sentry", "sentry"));
    assert!(path_matches("sentry", "sentry"));
    assert!(path_matches("m::x::sentry", "x::sentry"));
    assert!(!path_matches("xsentry", "sentry"));
    assert!(!path_matches("a::xsentry", "sentry"));
    assert!(!path_matches("sentry_again", "sentry"));
    assert!(!path_matches("a::sentry_again", "sentry"));
    assert!(!path_matches("a:sentry", "sentry"));
    assert!(!path_matches("anything", ""));
}

#[test]
fn manifest_is_unique_nonblank_and_at_least_the_pinned_size() {
    assert_eq!(manifest_problem(REQUIRED), None);
    assert!(REQUIRED.lines().count() >= REQUIRED_MINIMUM);
    assert!(manifest_problem("a\na\n").is_some_and(|e| e.contains("repeats a")));
    assert!(manifest_problem("a\n\nb\n").is_some_and(|e| e.contains("blank")));
    assert!(manifest_problem("a\n   \n").is_some_and(|e| e.contains("blank")));
    assert!(manifest_problem("a\nb\n").is_some_and(|e| e.contains("pinned minimum")));
}

#[test]
fn release_refuses_unclean_revisions_unless_allowed() {
    for revision in ["unavailable", "abc-unknown", "abc-dirty"] {
        assert!(unclean(revision), "{revision}");
        assert!(
            completion_line(true, revision, false, 9).is_err(),
            "{revision}"
        );
        assert_eq!(
            completion_line(true, revision, true, 9),
            Ok(format!(
                "DST complete, 9 distinct passing tests{UNCLEAN_SUFFIX}"
            ))
        );
        assert!(release_gate(true, revision, false).is_err());
    }
}

#[test]
fn check_mode_keeps_working_and_marks_unclean_runs() {
    let clean = "0123456789abcdef0123456789abcdef01234567";
    assert_eq!(
        completion_line(true, clean, false, 3),
        Ok("DST complete, 3 distinct passing tests".into())
    );
    assert_eq!(
        completion_line(true, clean, true, 3),
        Ok("DST complete, 3 distinct passing tests".into())
    );
    for revision in ["unavailable", "abc-dirty", "abc-unknown"] {
        assert_eq!(
            completion_line(false, revision, false, 3),
            Ok(format!(
                "DST complete, 3 distinct passing tests{UNCLEAN_SUFFIX}"
            ))
        );
    }
    assert!(release_gate(false, "abc-dirty", false).is_ok());
}
