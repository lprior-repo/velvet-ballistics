#![forbid(unsafe_code)]

use vb_core::workflow::source_metadata::{
    CompiledSecretRequirement, SecretNameRole, SourceMetadataError, WorkflowSourceMetadata,
};
use vb_core::{ids, limits};

macro_rules! check_assert_eq {
    ($($args:tt)*) => { velvet_ballistics_workspace_tests::try_assert_eq!($($args)*)? };
}
macro_rules! check_condition {
    ($($args:tt)*) => { velvet_ballistics_workspace_tests::ensure!($($args)*)? };
}
macro_rules! check_assert_ne { ($($args:tt)*) => {velvet_ballistics_workspace_tests::try_assert_ne!($($args)*)?}; }

#[path = "../../vb_core/src/workflow/source_metadata/tests.rs"]
mod source_metadata_tests;
