use vb_core::frame::RunFrame;
use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::value::SlotValue;
use vb_core::value_store::ValueStore;

use crate::primitives::collect::{CollectStates, collect_next, collect_page, collect_start};
use crate::primitives::for_each::{for_each_next, for_each_start};
use crate::primitives::reduce::{reduce_next, reduce_start};
use crate::primitives::repeat::{repeat_attempt, repeat_check, repeat_start};
use crate::test_harness::list_in_slot;

fn fresh_frame() -> Result<RunFrame, proptest::test_runner::TestCaseError> {
    Ok(crate::test_harness::fresh_frame(6, 10)?)
}

include!("reentry_tests/basic_reentry_tests.rs");
include!("reentry_tests/gwt_reentry_tests.rs");
include!("reentry_tests/proptest_reentry_tests.rs");
