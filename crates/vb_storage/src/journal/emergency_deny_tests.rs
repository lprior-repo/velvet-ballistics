#![forbid(unsafe_code)]

use crate::error::JournalError;
use crate::events::JournalEvent;
use crate::journal::EmergencyDenyState;
use crate::journal::FjallJournal;

fn expect_injected_batch_error(err: JournalError) -> Result<(), JournalError> {
    match err {
        JournalError::Fjall(fjall::Error::Io(e)) if e.kind() == std::io::ErrorKind::Other => {
            if e.to_string() == "injected batch commit failure (test hook)" {
                Ok(())
            } else {
                Err(JournalError::Fjall(fjall::Error::Io(
                    std::io::Error::other(format!("expected injected message, got: {}", e)),
                )))
            }
        }
        other => Err(JournalError::Fjall(fjall::Error::Io(
            std::io::Error::other(format!(
                "expected injected batch Io error, got: {:?}",
                other
            )),
        ))),
    }
}

fn test_journal() -> Result<(tempfile::TempDir, FjallJournal), JournalError> {
    let temp = tempfile::tempdir().map_err(|e| {
        JournalError::Fjall(fjall::Error::Io(std::io::Error::other(format!(
            "tempdir failed: {}",
            e
        ))))
    })?;
    let journal = FjallJournal::open(temp.path(), None)?;
    Ok((temp, journal))
}

#[test]
fn new_store_is_inactive() -> crate::test_assertions::TestResult {
    let (_temp, journal) = test_journal()?;
    let state = journal.emergency_deny_state()?;
    check_assert_eq!(state, EmergencyDenyState::Inactive);
    Ok(())
}

#[test]
fn activate_returns_active_state() -> crate::test_assertions::TestResult {
    let (_temp, journal) = test_journal()?;
    let state = journal.activate_emergency_deny()?;
    check_assert_eq!(state, EmergencyDenyState::Active);
    let read = journal.emergency_deny_state()?;
    check_assert_eq!(read, state);
    Ok(())
}

#[test]
fn repeated_activation_is_idempotent() -> crate::test_assertions::TestResult {
    let (_temp, journal) = test_journal()?;
    let first = journal.activate_emergency_deny()?;
    let second = journal.activate_emergency_deny()?;
    let third = journal.activate_emergency_deny()?;

    check_assert_eq!(first, EmergencyDenyState::Active);
    check_assert_eq!(second, EmergencyDenyState::Active);
    check_assert_eq!(third, EmergencyDenyState::Active);
    check_assert_eq!(first, second);
    check_assert_eq!(second, third);

    let read = journal.emergency_deny_state()?;
    check_assert_eq!(read, EmergencyDenyState::Active);
    Ok(())
}

#[test]
fn marker_persists_across_journal_close() -> crate::test_assertions::TestResult {
    let (temp, journal) = test_journal()?;
    let state = journal.activate_emergency_deny()?;
    check_assert_eq!(state, EmergencyDenyState::Active);

    let path = temp.path().to_owned();
    drop(journal);

    let reopened = FjallJournal::open(path, None)?;
    let read = reopened.emergency_deny_state()?;
    check_assert_eq!(read, EmergencyDenyState::Active);
    Ok(())
}

#[test]
fn separate_stores_are_isolated() -> crate::test_assertions::TestResult {
    let (_temp1, journal1) = test_journal()?;
    let (_temp2, journal2) = test_journal()?;

    journal1.activate_emergency_deny()?;

    let state2 = journal2.emergency_deny_state()?;
    check_assert_eq!(state2, EmergencyDenyState::Inactive);
    Ok(())
}

#[test]
fn malformed_marker_wrong_length_errors() -> crate::test_assertions::TestResult {
    let (_temp, journal) = test_journal()?;

    let bad_value: [u8; 5] = [1, 0, 0, 0, 0];
    journal
        .emergency_deny
        .insert(b"active", bad_value)
        .map_err(JournalError::Fjall)?;

    let result = journal.emergency_deny_state();
    let err = match result {
        Err(e) => e,
        Ok(_) => {
            return Err("wrong length should error".into());
        }
    };
    match err {
        JournalError::EmergencyDenyMarkerMalformed => {}
        other => {
            return Err(format!("expected Malformed error, got {:?}", other).into());
        }
    }

    let result = journal.activate_emergency_deny();
    let err = match result {
        Err(e) => e,
        Ok(_) => {
            return Err("activation should reject corrupt state".into());
        }
    };
    match err {
        JournalError::EmergencyDenyMarkerMalformed => {}
        other => {
            return Err(format!("expected Malformed error on activation, got {:?}", other).into());
        }
    }

    let stored = journal
        .emergency_deny
        .get(b"active")
        .map_err(JournalError::Fjall)?;
    if stored.is_none() {
        return Err("expected bad marker to still be present".into());
    }
    let stored_bytes = stored.as_ref().map(|v| v.to_vec());
    check_assert_eq!(
        stored_bytes,
        Some(bad_value.to_vec()),
        "expected exact raw bad bytes [1,0,0,0,0] preserved"
    );
    Ok(())
}

#[test]
fn unsupported_version_errors() -> crate::test_assertions::TestResult {
    let (_temp, journal) = test_journal()?;

    let bad_marker: [u8; 1] = [99];
    journal
        .emergency_deny
        .insert(b"active", bad_marker)
        .map_err(JournalError::Fjall)?;

    let result = journal.emergency_deny_state();
    let err = match result {
        Err(e) => e,
        Ok(_) => {
            return Err("unsupported version should error".into());
        }
    };
    match err {
        JournalError::EmergencyDenyMarkerUnsupportedVersion { version } => {
            check_assert_eq!(version, 99, "expected version 99");
        }
        other => {
            return Err(format!("expected UnsupportedVersion error, got {:?}", other).into());
        }
    }

    let result = journal.activate_emergency_deny();
    let err = match result {
        Err(e) => e,
        Ok(_) => {
            return Err("activation should reject unsupported version".into());
        }
    };
    match err {
        JournalError::EmergencyDenyMarkerUnsupportedVersion { version } => {
            check_assert_eq!(version, 99, "expected version 99 on activation");
        }
        other => {
            return Err(format!(
                "expected UnsupportedVersion error on activation, got {:?}",
                other
            )
            .into());
        }
    }

    let stored = journal
        .emergency_deny
        .get(b"active")
        .map_err(JournalError::Fjall)?;
    if stored.is_none() {
        return Err("expected bad marker to still be present".into());
    }
    let stored_bytes = stored.as_ref().map(|v| v.to_vec());
    check_assert_eq!(
        stored_bytes,
        Some(bad_marker.to_vec()),
        "expected exact raw bad bytes [99] preserved"
    );
    Ok(())
}

#[test]
fn malformed_empty_marker_errors() -> crate::test_assertions::TestResult {
    let (_temp, journal) = test_journal()?;

    journal
        .emergency_deny
        .insert(b"active", Vec::<u8>::new())
        .map_err(JournalError::Fjall)?;

    let result = journal.emergency_deny_state();
    let err = match result {
        Err(e) => e,
        Ok(_) => {
            return Err("empty marker should error".into());
        }
    };
    match err {
        JournalError::EmergencyDenyMarkerMalformed => {}
        other => {
            return Err(format!("expected Malformed error, got {:?}", other).into());
        }
    }

    let result = journal.activate_emergency_deny();
    let err = match result {
        Err(e) => e,
        Ok(_) => {
            return Err("activation should reject empty marker".into());
        }
    };
    match err {
        JournalError::EmergencyDenyMarkerMalformed => {}
        other => {
            return Err(format!("expected Malformed error on activation, got {:?}", other).into());
        }
    }

    let stored = journal
        .emergency_deny
        .get(b"active")
        .map_err(JournalError::Fjall)?;
    if stored.is_none() {
        return Err("expected empty marker to still be present".into());
    }
    let stored_bytes = stored.as_ref().map(|v| v.to_vec());
    check_assert_eq!(
        stored_bytes,
        Some(Vec::<u8>::new()),
        "expected exact empty bytes preserved"
    );
    Ok(())
}

#[test]
fn malformed_trailing_bytes_errors() -> crate::test_assertions::TestResult {
    let (_temp, journal) = test_journal()?;

    let bad_marker: [u8; 2] = [1, 0];
    journal
        .emergency_deny
        .insert(b"active", bad_marker)
        .map_err(JournalError::Fjall)?;

    let result = journal.emergency_deny_state();
    let err = match result {
        Err(e) => e,
        Ok(_) => {
            return Err("trailing bytes should error".into());
        }
    };
    match err {
        JournalError::EmergencyDenyMarkerMalformed => {}
        other => {
            return Err(format!("expected Malformed error, got {:?}", other).into());
        }
    }

    let result = journal.activate_emergency_deny();
    let err = match result {
        Err(e) => e,
        Ok(_) => {
            return Err("activation should reject trailing bytes".into());
        }
    };
    match err {
        JournalError::EmergencyDenyMarkerMalformed => {}
        other => {
            return Err(format!("expected Malformed error on activation, got {:?}", other).into());
        }
    }

    let stored = journal
        .emergency_deny
        .get(b"active")
        .map_err(JournalError::Fjall)?;
    if stored.is_none() {
        return Err("expected trailing bytes marker to still be present".into());
    }
    let stored_bytes = stored.as_ref().map(|v| v.to_vec());
    check_assert_eq!(
        stored_bytes,
        Some(bad_marker.to_vec()),
        "expected exact raw bytes [1,0] preserved"
    );
    Ok(())
}

#[test]
fn precommit_batch_failure_returns_error_not_success() -> crate::test_assertions::TestResult {
    let (_temp, journal) = test_journal()?;

    journal.fail_next_batch_commit_for_test();

    let result = journal.activate_emergency_deny();
    let err = match result {
        Err(e) => e,
        Ok(_) => {
            return Err("precommit batch failure should return error".into());
        }
    };
    expect_injected_batch_error(err)?;

    let read = journal.emergency_deny_state()?;
    check_assert_eq!(read, EmergencyDenyState::Inactive);
    Ok(())
}

#[test]
fn retry_after_injected_failure() -> crate::test_assertions::TestResult {
    let (_temp, journal) = test_journal()?;

    journal.fail_next_batch_commit_for_test();

    let result = journal.activate_emergency_deny();
    let err = match result {
        Err(e) => e,
        Ok(_) => {
            return Err("first activation should fail".into());
        }
    };
    expect_injected_batch_error(err)?;

    let retry_result = journal.activate_emergency_deny()?;
    check_assert_eq!(retry_result, EmergencyDenyState::Active);

    let read = journal.emergency_deny_state()?;
    check_assert_eq!(read, EmergencyDenyState::Active);
    Ok(())
}

#[test]
fn already_active_retry_performs_strict_persistence() -> crate::test_assertions::TestResult {
    let (temp, journal) = test_journal()?;

    let first = journal.activate_emergency_deny()?;
    check_assert_eq!(first, EmergencyDenyState::Active);

    journal.fail_next_batch_commit_for_test();

    let result = journal.activate_emergency_deny();
    let err = match result {
        Err(e) => e,
        Ok(_) => {
            return Err("retry activation should fail on injected fault".into());
        }
    };
    expect_injected_batch_error(err)?;

    let retry = journal.activate_emergency_deny()?;
    check_assert_eq!(retry, EmergencyDenyState::Active);

    let path = temp.path().to_owned();
    drop(journal);
    let reopened = FjallJournal::open(path, None)?;
    let read = reopened.emergency_deny_state()?;
    check_assert_eq!(read, EmergencyDenyState::Active);
    Ok(())
}

#[test]
fn activation_does_not_corrupt_run_events() -> crate::test_assertions::TestResult {
    use crate::EventSeq;
    use vb_core::RunId;

    let (_temp, journal) = test_journal()?;

    let run = RunId::new(42);
    let event = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: vb_core::WorkflowDigest::from_bytes([0; 32]),
    };

    journal.append_journaled(&event)?;

    journal.activate_emergency_deny()?;

    let events = journal.events_for_run(run)?;
    check_assert_eq!(events.len(), 1, "expected 1 event");
    check_assert_eq!(
        events.first(),
        Some(&event),
        "expected exact event identity"
    );
    Ok(())
}
