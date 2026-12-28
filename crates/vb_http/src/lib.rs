#![forbid(unsafe_code)]

mod actions;
mod decode;
mod error;
mod github;
mod limit_policy;
mod limits;
mod observation;
mod projection_policy;
mod request;
pub mod request_profile;
mod transport;
mod workflows;

pub use actions::{RepositoryRef, WorkflowCountAction, WorkflowObservationFailure};
pub use decode::{DecodeError, DecodeLimits};
pub use error::{AttemptFailure, RequestRejection};
pub use limits::HttpLimits;
pub use observation::{
    HttpObservation, HttpObservationWithHeaders, ObservedResponseHeader, ResponseStatus,
};
pub use request::{JsonMediaType, PinnedGet};
pub use transport::{get_once, get_once_with_headers};
pub use workflows::{WorkflowCount, decode_workflow_count_body};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub fn observe_workflow_count(
    action: &WorkflowCountAction,
) -> std::result::Result<WorkflowCount, WorkflowObservationFailure> {
    let started = std::time::Instant::now();
    let observed = action.observe()?;
    if !limit_policy::on_time(started.elapsed().as_nanos(), action.deadline().as_nanos()) {
        return Err(AttemptFailure::Timeout.into());
    }
    Ok(observed)
}

#[cfg(test)]
mod workflow_tests;

#[cfg(test)]
mod test_support;

#[cfg(feature = "local-conformance")]
mod local_conformance;

#[doc = r###"```
use vb_http::{
    ExecutedLocalHttpConformance, LocalCleanupState, LocalConformanceFailure,
    poll_local_conformance_cleanup, run_local_conformance,
};

let run: fn() -> Result<ExecutedLocalHttpConformance, LocalConformanceFailure> =
    run_local_conformance;
let poll: fn() -> LocalCleanupState = poll_local_conformance_cleanup;
let _bindings = (run, poll);
```"###]
#[cfg(feature = "local-conformance")]
pub use local_conformance::{
    ExecutedLocalHttpConformance, LocalCleanupState, LocalConformanceFailure,
    poll_local_conformance_cleanup, run_local_conformance,
};

#[cfg(test)]
fn fixture_error(error: impl std::fmt::Debug) -> proptest::test_runner::TestCaseError {
    proptest::test_runner::TestCaseError::fail(format!("{error:?}"))
}
