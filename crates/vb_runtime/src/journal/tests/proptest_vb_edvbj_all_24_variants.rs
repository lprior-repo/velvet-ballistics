use proptest::prelude::*;

const VARIANT_COUNT: u8 = 24;

const RUN_FAILED_TAG: u8 = 6;

const EXPECTED_KINDS: [&str; 24] = [
    "RunSubmitted",
    "RunAdmission",
    "CompatibilityDecision",
    "TenantAdmission",
    "RetryCheckpoint",
    "RunFinished",
    "RunFailed",
    "RunCancelled",
    "RunKilled",
    "ActionScheduled",
    "ActionCompleted",
    "ActionScheduledTicket",
    "ActionCompletedEnvelope",
    "ActionFailed",
    "ActionAbandoned",
    "WaitScheduled",
    "WaitResolved",
    "AskScheduled",
    "AskAnswered",
    "AskTimedOut",
    "SlotWritten",
    "StepStarted",
    "StepSucceeded",
    "Resumed",
];

fn ticket_fixture() -> vb_core::action::ActionTicket {
    vb_core::action::ActionTicket {
        run: RunId::new(1),
        step: StepIdx::new(0),
        seq: vb_core::ids::SeqNo::new(0),
        action: ActionId::new(1),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 1,
        fencing_token: 0,
    }
}

fn admission_fixture() -> crate::admission::RunAdmission {
    crate::admission::RunAdmission::new(
        WorkflowDigest::from_bytes([42; 32]),
        RunId::new(1),
        vb_core::capability::CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Relaxed,
    )
}

fn compat_decision_fixture() -> vb_storage::compat::CompatDecision {
    let held = vb_storage::compat::SchemaVersion::new(1, 0, 0);
    vb_storage::compat::decide_boundary(
        vb_storage::compat::artifact_ir_version_inputs(held),
        vb_storage::compat::schema_version_digest(held),
        vb_storage::compat::schema_version_digest(vb_storage::compat::CURRENT_IR_VERSION),
    )
}

fn event_for_tag(tag: u8) -> Option<RuntimeJournalEvent> {
    let run = RunId::new(1);
    let workflow = WorkflowDigest::from_bytes([42; 32]);
    let step = StepIdx::new(0);
    let action = ActionId::new(1);
    match tag {
        0 => Some(RuntimeJournalEvent::RunSubmitted { run, workflow }),
        1 => Some(RuntimeJournalEvent::RunAdmission {
            admission: admission_fixture(),
        }),
        2 => Some(RuntimeJournalEvent::CompatibilityDecision {
            run,
            decision: compat_decision_fixture(),
        }),
        3 => Some(RuntimeJournalEvent::TenantAdmission {
            run,
            tenant: vb_core::ids::TenantId::new(7),
            cost_units: 42,
        }),
        4 => Some(RuntimeJournalEvent::RetryCheckpoint {
            run,
            attempt: 1,
            step,
            payload_digest: [0; 32],
            payload: Vec::new(),
        }),
        5 => Some(RuntimeJournalEvent::RunFinished {
            run,
            result: SlotIdx::new(0),
            attempt: 1,
        }),
        6 => Some(RuntimeJournalEvent::RunFailed { run, attempt: 1 }),
        7 => Some(RuntimeJournalEvent::RunCancelled {
            run,
            reason: None,
            attempt: 1,
        }),
        8 => Some(RuntimeJournalEvent::RunKilled { run, attempt: 1 }),
        9 => Some(RuntimeJournalEvent::ActionScheduled { run, step, action }),
        10 => Some(RuntimeJournalEvent::ActionCompleted { run, step, action }),
        11 => Some(RuntimeJournalEvent::ActionScheduledTicket {
            ticket: ticket_fixture(),
            input: SlotIdx::new(0),
            output: SlotIdx::new(1),
            action_abi_digest: workflow,
        }),
        12 => Some(RuntimeJournalEvent::ActionCompletedEnvelope {
            ticket: ticket_fixture(),
            output: SlotIdx::new(1),
            value: Vec::new(),
            encoded_len: 0,
            taint: Taint::Clean,
            value_digest: [0; 32],
            action_abi_digest: workflow,
        }),
        13 => Some(RuntimeJournalEvent::ActionFailed {
            run,
            step,
            action,
            attempt: 1,
        }),
        14 => Some(RuntimeJournalEvent::ActionAbandoned {
            ticket: ticket_fixture(),
        }),
        15 => Some(RuntimeJournalEvent::WaitScheduled { run, step }),
        16 => Some(RuntimeJournalEvent::WaitResolved { run, step }),
        17 => Some(RuntimeJournalEvent::AskScheduled { run, step }),
        18 => Some(RuntimeJournalEvent::AskAnswered {
            run,
            step,
            slot: SlotIdx::new(0),
        }),
        19 => Some(RuntimeJournalEvent::AskTimedOut { run, step }),
        20 => Some(RuntimeJournalEvent::SlotWritten {
            run,
            slot: SlotIdx::new(0),
            value: Vec::new(),
            taint: Taint::Clean,
            extra: None,
        }),
        21 => Some(RuntimeJournalEvent::StepStarted {
            run,
            step,
            attempt: 1,
        }),
        22 => Some(RuntimeJournalEvent::StepSucceeded {
            run,
            step,
            output: SlotIdx::new(1),
            attempt: 1,
        }),
        23 => Some(RuntimeJournalEvent::Resumed {
            run,
            timestamp: 1_700_000_000,
        }),
        _ => None,
    }
}

fn assert_variant_maps_without_fabrication(tag: u8) -> proptest::test_runner::TestCaseResult {
    let event = event_for_tag(tag)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("tag maps to a fixture"))?;
    proptest::prop_assert_eq!(event.kind(), EXPECTED_KINDS[usize::from(tag)]);
    let seq = EventSeq::new(7);
    let mapped = StorageRuntimeJournal::storage_event(event, seq)?;
    let is_run_failed = matches!(mapped, JournalEvent::RunFailedEvent { .. });
    proptest::prop_assert_eq!(is_run_failed, tag == RUN_FAILED_TAG);
    Ok(())
}

proptest! {
    #[test]
    fn no_variant_fabricates_run_failed(tag in 0u8..VARIANT_COUNT) {
        assert_variant_maps_without_fabrication(tag)?;
    }
}

#[test]
fn every_variant_maps_without_fabrication() -> proptest::test_runner::TestCaseResult {
    for tag in 0..VARIANT_COUNT {
        assert_variant_maps_without_fabrication(tag)?;
    }
    Ok(())
}

#[test]
fn projected_record_sizes_and_offsets() -> Result<(), Box<dyn std::error::Error>> {
    for raw in [0, 1, 127, 128, 16384, u64::MAX - 1, u64::MAX] {
        let seq = EventSeq::new(raw);
        for offset in [0usize, 1, 2, 127, usize::MAX] {
            let wide = u128::from(raw) + u128::try_from(offset)?;
            let result = StorageRuntimeJournal::sequence_at_offset(seq, offset);
            if result.ok().map(EventSeq::get) != u64::try_from(wide).ok() {
                return Err("offset wrapped or refused".into());
            }
        }
        for tag in 0..VARIANT_COUNT {
            let event = event_for_tag(tag).ok_or("tag")?;
            let stored = StorageRuntimeJournal::storage_event(event, seq)?;
            let expected = postcard::experimental::serialized_size(&stored)?;
            if stored.seq() != seq
                || super::storage_event_bytes(&stored)? != u64::try_from(expected)?
            {
                return Err(format!("wrong sequence or byte count for tag {tag}").into());
            }
        }
    }
    Ok(())
}

#[test]
fn projected_slot_taint_and_extra() -> Result<(), Box<dyn std::error::Error>> {
    for taint in [
        Taint::Clean,
        Taint::Secret,
        Taint::DerivedFromSecret,
        Taint::Random,
        Taint::TimeDependent,
    ] {
        for extra in [
            None,
            Some(Vec::new()),
            Some(vec![0; 127]),
            Some((0..=255).collect()),
        ] {
            let bytes =
                super::encoded_slot_taint_extra(taint, extra.clone())?.ok_or("missing taint")?;
            let Ok(vb_storage::DecodedSlotWrittenExtra::Envelope(decoded)) =
                vb_storage::decode_slot_written_extra(&bytes)
            else {
                return Err("not a taint envelope".into());
            };
            if decoded.taint != taint || decoded.frame_extra != extra {
                return Err("lost taint or extra".into());
            }
        }
    }
    Ok(())
}
