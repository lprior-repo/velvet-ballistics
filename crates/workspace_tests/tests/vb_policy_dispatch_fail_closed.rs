#![forbid(unsafe_code)]

#[path = "common/mod.rs"]
mod common;

#[path = "vb_policy_dispatch_fail_closed/fixtures.rs"]
mod fixtures;

#[path = "vb_hk1j8_fixture/scoped_grant_fixture.rs"]
mod scoped_grant_fixture;

use fixtures::*;

use std::sync::Arc;
use vb_core::action_pack::RecoveryClass;
use vb_core::ids::{ActionId, RunId, SlotIdx, StepIdx};
use vb_core::policy::{
    CurrentPolicyIdentity, DecisionCode, DecisionRecord, InfluenceState, PinnedAdmissionPolicy,
    PolicyDigest, PolicyLayer, PolicyRule, RuntimePolicy,
};
use vb_core::value::{SlotValue, Taint};
use vb_runtime::RuntimeError;
use vb_runtime::journal::StorageRuntimeJournal;
use vb_runtime::runtime::{RegisteredExecutionError, Runtime};
use vb_storage::executor::{ExecutorCatalog, FjallRegister};
use vb_storage::{EventSeq, FjallConfig, FjallJournal};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[path = "vb_policy_dispatch_fail_closed/suspended.rs"]
mod suspended;

#[path = "vb_policy_dispatch_fail_closed/emergency.rs"]
mod emergency;

#[path = "vb_policy_dispatch_fail_closed/strict_failure.rs"]
mod strict_failure;
