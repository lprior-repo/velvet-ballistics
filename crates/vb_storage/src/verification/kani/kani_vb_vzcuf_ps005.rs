#[cfg(kani)]
mod kani_encoding_ps005 {
    use crate::codec::payload::{frame_payload, record_capacity};
    use crate::constants::{MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES};
    use crate::events::JournalEvent;
    use crate::types::EventSeq;
    use vb_core::{RunId, WorkflowDigest};

    #[kani::proof]
    #[kani::unwind(3)]
    fn check_encoded_length_minimum() {
        let header: [u8; 60] = kani::any();
        let bytes: [u8; 16] = kani::any();
        let n = 1 + kani::any::<usize>() % bytes.len();
        let framed = frame_payload(&header, &bytes[..n], 60 + n);
        assert!(framed.len() > 60 && framed.len() == 60 + n);
    }

    #[kani::proof]
    #[kani::unwind(1)]
    fn check_payload_only_underestimates() {
        let payload: u32 = kani::any();
        let total = record_capacity(payload as usize);
        assert!(matches!(total, Some(n) if n > payload as usize && n - payload as usize == 60));
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn check_multiple_event_kinds_encode() {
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

    #[kani::proof]
    fn check_max_encoded_fits_u64() {
        use crate::constants::RECORD_HEADER_LEN;
        assert!(matches!(
            crate::codec::payload::payload_len_u32(
                MAX_JOURNAL_EVENT_PAYLOAD_BYTES as usize,
                MAX_JOURNAL_EVENT_PAYLOAD_BYTES
            ),
            Ok(MAX_JOURNAL_EVENT_PAYLOAD_BYTES)
        ));
        let max_encoded = RECORD_HEADER_LEN as u64 + MAX_JOURNAL_EVENT_PAYLOAD_BYTES as u64;
        assert!(
            max_encoded < u64::MAX,
            "max encoded = {max_encoded}, must be < u64::MAX"
        );
    }

    #[kani::proof]
    fn check_record_kind_mapping() {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0u8; 32]),
        };
        let kind = event.record_kind();
        assert_eq!(kind.id(), 10u16, "RunAccepted wire kind is 10");
    }
}
