#![forbid(unsafe_code)]
use crate::codec::payload::{frame_payload, payload_len_u32, record_capacity};
use crate::constants::MAGIC_JOURNAL_EVENT;
use crate::{EventSeq, JournalEvent};
use vb_core::{RunId, WorkflowDigest};

#[kani::proof]
#[kani::unwind(4)]
fn frame_event_kind_mapping() {
    let run = RunId::new(1);

    let events = [
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0u8; 32]),
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: vb_core::StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(2),
            step: vb_core::StepIdx::new(0),
            output: vb_core::SlotIdx::new(0),
        },
    ];

    // Exercise each actual event mapping and the encoder's family gate.
    let index = kani::any::<usize>() % events.len();
    let kind = events[index].record_kind();
    let verdict = core::mem::ManuallyDrop::new(crate::codec::validate_record_kind_family(
        MAGIC_JOURNAL_EVENT,
        kind.id(),
    ));
    assert!(verdict.is_ok());
    assert_eq!(
        kind,
        [
            crate::RecordKind::RunAccepted,
            crate::RecordKind::StepStarted,
            crate::RecordKind::StepSucceeded
        ][index]
    );
    kani::cover!(index == 0, "accepted");
    kani::cover!(index == 1, "started");
    kani::cover!(index == 2, "succeeded");
}

// Include usize overflow as well as every representable payload length.
#[kani::proof]
#[kani::unwind(1)]
fn frame_checked_capacity() {
    let len: usize = kani::any();
    match record_capacity(len) {
        Some(total) => assert!(total >= len && total - len == 60),
        None => assert!(len > usize::MAX - 60),
    }
    kani::cover!(len == usize::MAX - 59, "first addition overflow");
}

#[kani::proof]
#[kani::unwind(1)]
fn frame_payload_limit_fields() {
    let len: usize = kani::any();
    let limit: u32 = kani::any();
    let result = core::mem::ManuallyDrop::new(payload_len_u32(len, limit));
    if len <= limit as usize {
        assert!(matches!(*result, Ok(n) if n as usize == len));
    } else {
        let clipped = len.min(u32::MAX as usize) as u32;
        assert!(
            matches!(*result, Err(crate::JournalError::PayloadTooLarge { len: n, max }) if n == clipped && max == limit)
        );
    }
    kani::cover!(len > u32::MAX as usize, "unrepresentable");
    kani::cover!(len == limit as usize, "exact fit");
}

// A symbolic offset checks the header, the join and every body position.
#[kani::proof]
#[kani::unwind(3)]
fn frame_exact_bytes_and_length() {
    let header: [u8; 60] = kani::any();
    let body: [u8; 32] = kani::any();
    let n = kani::any::<usize>() % 33;
    let frame = frame_payload(&header, &body[..n], 60 + n);
    let i = kani::any::<usize>() % (60 + n);
    assert_eq!(frame.len(), 60 + n);
    assert_eq!(frame[i], if i < 60 { header[i] } else { body[i - 60] });
}

#[kani::proof]
#[kani::unwind(3)]
fn frame_deterministic_and_sensitive() {
    let header: [u8; 60] = kani::any();
    let left: [u8; 32] = kani::any();
    let mut right = left;
    let i = kani::any::<usize>() % 32;
    let delta: u8 = kani::any();
    right[i] ^= delta;
    let first = frame_payload(&header, &left, 92);
    let second = frame_payload(&header, &right, 92);
    let j = kani::any::<usize>() % 92;
    assert_eq!(first.len(), 92);
    assert_eq!(second.len(), 92);
    assert_eq!(first[60 + i] ^ second[60 + i], delta);
    if j != 60 + i {
        assert_eq!(first[j], second[j]);
    }
}
