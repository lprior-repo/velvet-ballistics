use super::super::super::{TraceReplayInput, TraceReplayMode, replay_driver};
use crate::recovery::tests::deterministic_plan;
use crate::test_assertions::TestResult;
use vb_core::RunId;

#[test]
fn optional_headers_and_origin_require_the_exact_open_position() -> TestResult {
    let plan = deterministic_plan()?;
    let input = TraceReplayInput {
        initial_inputs: &[],
        store_checkpoint: None,
        rewind_points: &[],
        mode: TraceReplayMode::Scalar,
    };
    let mut replay = replay_driver(&plan, &input, &[], RunId::new(817))?;
    replay.accepted = true;
    replay.admitted = true;
    replay.budgeted_admission = true;
    for expected in [0, 2, u64::MAX] {
        replay.next_admission_seq = expected;
        for seq in [0, 1, 2, 3, u64::MAX] {
            check_assert_eq!(replay.valid_optional_admission(seq, true), seq == expected);
            check_assert_eq!(replay.valid_optional_admission(seq, false), seq == expected);
            check_assert_eq!(replay.valid_budget_origin(seq), seq == expected);
        }
    }
    check_flags(&mut replay);
    Ok(())
}

fn check_flags(replay: &mut super::Driver<'_>) {
    let seq = replay.next_admission_seq;
    for mask in 0u8..128 {
        replay.accepted = mask & 1 != 0;
        replay.admitted = mask & 2 != 0;
        replay.admission_prefix_closed = mask & 4 != 0;
        replay.origin_seen = mask & 8 != 0;
        replay.compatibility_seen = mask & 16 != 0;
        replay.tenant_seen = mask & 32 != 0;
        replay.budgeted_admission = mask & 64 != 0;
        let open = mask & 15 == 3;
        assert_eq!(
            replay.valid_optional_admission(seq, true),
            open && mask & 16 == 0
        );
        assert_eq!(
            replay.valid_optional_admission(seq, false),
            open && mask & 32 == 0
        );
        assert_eq!(replay.valid_budget_origin(seq), open && mask & 64 != 0);
    }
}
