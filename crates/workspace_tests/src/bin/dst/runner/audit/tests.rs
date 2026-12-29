use super::*;

#[test]
fn empty_selection_fails_closed() {
    assert!(selection_problem("running 0 tests\n\ntest result: ok. 0 passed").is_some());
    assert!(selection_problem("running 1 test\ntest a ... ok\n").is_none());
    assert!(selection_problem("running 2 tests\ntest a ... ok\nrunning 0 tests\n").is_some());
    assert!(selection_problem("test a ... ok\n").is_some(), "no header");
    assert!(selection_problem("running invalid tests\n").is_some());
    assert!(selection_problem("running 1 test\nrunning 18446744073709551616 tests\n").is_some());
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
fn manifest_is_unique_nonblank_and_matches_the_reviewed_set() {
    assert_eq!(manifest_problem(REQUIRED), None);
    let reordered = REQUIRED.lines().rev().collect::<Vec<_>>().join("\r\n");
    assert_eq!(manifest_problem(&reordered), None);
    assert!(manifest_problem("a\na\n").is_some_and(|e| e.contains("repeats a")));
    assert!(manifest_problem("a\n\nb\n").is_some_and(|e| e.contains("blank")));
    assert!(manifest_problem("a\n   \n").is_some_and(|e| e.contains("blank")));
    assert!(manifest_problem("a\nb\n").is_some());
}

#[test]
fn queue_edges_and_exact_replay_controls_are_required() {
    for name in [
        "action_queue_replays_tlc_edges",
        "ipc::recover_requires_its_production_binding",
        "ipc::drive_rejects_reordered_effects_with_unchanged_state",
        "replay_rejects_effect_reordering_with_the_same_final_state",
        "replay_rejects_a_dropped_tla_action_mapping",
    ] {
        assert!(REQUIRED.lines().any(|required| required == name), "{name}");
    }
}

#[test]
fn every_required_replay_resists_omission_and_equal_count_substitution() {
    for name in REQUIRED.lines() {
        let others = REQUIRED
            .lines()
            .filter(|line| *line != name)
            .collect::<Vec<_>>();
        let mut manifest = others.join("\n");
        assert!(manifest_problem(&manifest).is_some(), "omitted {name}");
        manifest.push_str("\nrunner::missing_ignored_and_lookalike_tests_fail_closed");
        assert!(manifest_problem(&manifest).is_some(), "replaced {name}");
    }
}

#[test]
fn release_requires_identifiable_sources_even_with_the_override() {
    for revision in ["unavailable", "abc-unknown"] {
        for allow in [true, false] {
            assert!(completion_line(true, revision, revision, allow, 9).is_err());
            assert!(require_same_revision(revision, revision).is_err());
        }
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
fn toolchain_and_cargo_changes_mark_the_campaign_dirty() -> std::io::Result<()> {
    let dir = tempfile::tempdir()?;
    for path in [
        "rust-toolchain.toml",
        "rust-toolchain",
        "Cargo.toml",
        "Cargo.lock",
        "contracts",
        ".cargo",
    ] {
        std::fs::write(dir.path().join(path), "changed")?;
        let end = super::super::revision_from(dir.path(), |args| match args {
            ["rev-parse", "--verify", "HEAD"] => Some("abc\n".into()),
            ["status", ..] if args.contains(&path) => Some(format!(" M {path}\0")),
            ["status", ..] => Some(String::new()),
            _ => None,
        });
        if !end.ends_with("-dirty") {
            return Err(std::io::Error::other(format!("{path}: {end}")));
        }
        if completion_line(true, "abc", &end, true, 1).is_ok() {
            return Err(std::io::Error::other(format!(
                "{path}: accepted dirty completion"
            )));
        }
    }
    Ok(())
}

#[test]
fn same_status_cannot_hide_changed_sources() -> std::io::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("model file\nv1");
    for status in [" M", "M ", "MM", "??"] {
        let snapshot = || {
            super::super::revision_from(dir.path(), |args| match args {
                ["rev-parse", "--verify", "HEAD"] => Some("abc\n".into()),
                ["status", ..] => Some(format!("{status} model file\nv1\0 D removed\0")),
                _ => None,
            })
        };
        std::fs::write(&path, b"first\0second")?;
        let before = snapshot();
        if release_gate(true, &before, false).is_ok() {
            return Err(std::io::Error::other(format!(
                "{status}: accepted dirty release"
            )));
        }
        let line = completion_line(true, &before, &snapshot(), true, 9);
        if line
            != Ok(format!(
                "DST complete, 9 distinct passing tests{UNCLEAN_SUFFIX}"
            ))
        {
            return Err(std::io::Error::other(format!(
                "{status}: unexpected completion {line:?}"
            )));
        }
        std::fs::write(&path, b"second\0first")?;
        let after = snapshot();
        if !after.ends_with("-dirty") {
            return Err(std::io::Error::other(format!("{status}: {after}")));
        }
        if completion_line(true, &before, &after, true, 9).is_ok() {
            return Err(std::io::Error::other(format!(
                "{status}: accepted changed completion"
            )));
        }
        if require_same_revision(&before, &after).is_ok() {
            return Err(std::io::Error::other(format!(
                "{status}: accepted changed revision"
            )));
        }
    }
    Ok(())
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
