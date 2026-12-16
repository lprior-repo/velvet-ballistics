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
            completion_line(true, revision, revision, false, 9).is_err(),
            "{revision}"
        );
        assert_eq!(
            completion_line(true, revision, revision, true, 9),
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
        completion_line(true, clean, clean, false, 3),
        Ok("DST complete, 3 distinct passing tests".into())
    );
    assert_eq!(
        completion_line(true, clean, clean, true, 3),
        Ok("DST complete, 3 distinct passing tests".into())
    );
    for revision in ["unavailable", "abc-dirty", "abc-unknown"] {
        assert_eq!(
            completion_line(false, revision, revision, false, 3),
            Ok(format!(
                "DST complete, 3 distinct passing tests{UNCLEAN_SUFFIX}"
            ))
        );
    }
    assert!(release_gate(false, "abc-dirty", false).is_ok());
}

#[test]
fn release_and_shards_reject_revision_drift_including_after_the_last_test() {
    let start = "0123456789abcdef0123456789abcdef01234567";
    let other = "1123456789abcdef0123456789abcdef01234567";
    let dirty = format!("{start}-dirty");
    let unknown = format!("{start}-unknown");
    for end in [other, dirty.as_str(), unknown.as_str(), "unavailable"] {
        let problem = format!("DST revision changed from {start} to {end} during the campaign");
        assert_eq!(require_same_revision(start, end), Err(problem.clone()));
        for allow_dirty in [false, true] {
            assert_eq!(
                completion_line(true, start, end, allow_dirty, 3),
                Err(problem.clone())
            );
        }
        assert_eq!(
            completion_line(false, start, end, false, 3),
            Ok(format!(
                "DST complete, 3 distinct passing tests{UNCLEAN_SUFFIX}"
            ))
        );
    }
}

#[test]
fn toolchain_and_cargo_changes_mark_the_campaign_dirty() {
    for path in [
        "rust-toolchain.toml",
        "rust-toolchain",
        "Cargo.toml",
        "Cargo.lock",
        ".cargo",
    ] {
        let end = super::super::revision_from(|args| match args {
            ["rev-parse", "--verify", "HEAD"] => Some("abc\n".into()),
            ["status", ..] if args.contains(&path) => Some(format!(" M {path}\n")),
            ["status", ..] => Some(String::new()),
            _ => None,
        });
        assert_eq!(end, "abc-dirty", "{path}");
        assert!(completion_line(true, "abc", &end, true, 1).is_err());
    }
}

#[test]
fn dirty_start_cannot_be_upgraded_to_clean_evidence() {
    let clean = "0123456789abcdef0123456789abcdef01234567";
    let dirty = format!("{clean}-dirty");
    assert!(release_gate(true, &dirty, true).is_ok());
    assert!(completion_line(true, &dirty, clean, true, 3).is_err());
    assert_eq!(
        completion_line(false, &dirty, clean, true, 3),
        Ok(format!(
            "DST complete, 3 distinct passing tests{UNCLEAN_SUFFIX}"
        ))
    );
}
