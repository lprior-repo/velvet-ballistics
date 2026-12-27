#![allow(dead_code, unused_imports)]

pub(crate) mod test_fixtures;

include!("tests/chunk_001.rs");
include!("tests/chunk_002.rs");
include!("tests/chunk_003.rs");
include!("tests/chunk_004.rs");
include!("tests/chunk_005.rs");
include!("tests/chunk_006.rs");
include!("tests/chunk_007.rs");
include!("tests/chunk_008.rs");
include!("tests/chunk_009.rs");
include!("tests/chunk_010.rs");
include!("tests/chunk_011.rs");
include!("tests/chunk_012.rs");
include!("tests/chunk_013.rs");
include!("tests/chunk_014.rs");
include!("tests/chunk_015.rs");
include!("tests/chunk_016.rs");
include!("tests/chunk_017.rs");
include!("tests/chunk_018.rs");
include!("tests/chunk_019.rs");
include!("tests/chunk_020.rs");
include!("tests/chunk_021.rs");
include!("tests/chunk_022.rs");
include!("tests/chunk_023.rs");
include!("tests/chunk_024.rs");
include!("tests/chunk_025.rs");
include!("tests/chunk_026.rs");
include!("tests/chunk_027.rs");
include!("tests/chunk_028.rs");
include!("tests/chunk_029.rs");
include!("tests/chunk_030.rs");
include!("tests/chunk_031.rs");
include!("tests/tick_shard_tests.rs");

#[path = "tests/submission_parity.rs"]
mod submission_parity;

// Give verification harnesses the same decision used by Shard::handle_resume.
#[cfg(kani)]
pub(crate) use super::resume_decision::{ResumeDecision, resume_decision};
