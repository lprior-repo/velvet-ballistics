#![forbid(unsafe_code)]

#[path = "vb_c4hzw_legacy_admission/policy_dispatch.rs"]
mod policy_dispatch;

#[path = "vb_c4hzw_legacy_admission/legacy_workflow.rs"]
mod legacy_workflow;

#[path = "vb_c4hzw_legacy_admission/legacy_admission_test.rs"]
mod legacy_admission_test;

#[path = "vb_c4hzw_legacy_admission/forged_admission_test.rs"]
mod forged_admission_test;

#[path = "vb_hk1j8_fixture/scoped_grant_fixture.rs"]
mod scoped_grant_fixture;

#[path = "common/mod.rs"]
mod common;
