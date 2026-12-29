use vb_storage::recovery::RecoveryError;
use vb_storage::{EventSeq, JournalError, JournalFault};

fn gap(actual: u64) -> RecoveryError {
    JournalError::SequenceGap {
        expected: EventSeq::new(1),
        actual: EventSeq::new(actual),
    }
    .into()
}

#[test]
fn journal_recovery_equality_is_reflexive_symmetric_and_payload_sensitive() {
    let errors = [
        gap(2),
        gap(2),
        gap(3),
        JournalError::QueueShutdown.into(),
        JournalError::QueueShutdown.into(),
        JournalError::QueueFull.into(),
        RecoveryError::ArtifactDecodeFailed,
    ];
    let classes = [0, 0, 1, 2, 2, 3, 4];
    assert_eq!(errors.len(), classes.len());
    let cases = errors.iter().zip(classes).enumerate();
    for (i, (left, left_class)) in cases.clone() {
        for (j, (right, right_class)) in cases.clone() {
            assert_eq!(left == right, left_class == right_class, "{i}, {j}");
        }
    }
}

#[test]
fn readback_equality_preserves_nested_fault_class_and_variant() {
    let wrap = |error| RecoveryError::from(JournalError::CompiledIrReadback(Box::new(error)));
    let record = wrap(JournalError::BadMagic { found: 1 });
    let store = wrap(JournalError::QueueShutdown);
    assert_eq!(record, wrap(JournalError::BadMagic { found: 1 }));
    assert_ne!(record, wrap(JournalError::BadMagic { found: 2 }));
    assert_ne!(record, store);
    for (error, fault) in [(record, JournalFault::Record), (store, JournalFault::Store)] {
        assert!(matches!(error, RecoveryError::Journal(inner) if inner.fault() == fault));
    }
}

#[test]
fn journal_io_equality_uses_path_and_os_code_through_trim() {
    let locked = |path: &str, code| JournalError::ProcessLockIo {
        path: std::path::PathBuf::from(path).into_boxed_path(),
        source: std::io::Error::from_raw_os_error(code),
    };
    let trim = |error| JournalError::Trim(Box::new(vb_storage::TrimError::Journal(error)));
    let left = trim(locked("a", 2));
    assert_eq!(left.fault(), JournalFault::Store);
    assert_eq!(left, trim(locked("a", 2)));
    assert_ne!(left, trim(locked("b", 2)));
    assert_ne!(left, trim(locked("a", 13)));
    assert_ne!(left, locked("a", 2));
}

#[test]
fn fjall_equality_distinguishes_sources_with_the_same_store_class() {
    let wrap = |source| RecoveryError::from(JournalError::Fjall(source));
    assert_eq!(wrap(fjall::Error::Locked), wrap(fjall::Error::Locked));
    assert_ne!(wrap(fjall::Error::Locked), wrap(fjall::Error::Poisoned));
    assert_ne!(
        wrap(fjall::Error::InvalidTag(("key", 1))),
        wrap(fjall::Error::InvalidTag(("key", 2)))
    );
}
