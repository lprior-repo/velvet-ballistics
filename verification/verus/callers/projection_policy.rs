const CALLS: [&str; 1] = ["projection_policy::select"];

#[path = "crates/vb_http/src/actions.rs"]
mod actions {
pub(crate) fn project_workflow_count(
    observed: &HttpObservation,
    limits: DecodeLimits,
) -> Result<WorkflowCount, WorkflowObservationFailure> {
    use crate::projection_policy::{self, Projection};
    match projection_policy::select(observed.status(), observed.has_json_media_type()) {
        Projection::Status => Err(WorkflowObservationFailure::Status(
            observed.response_status(),
        )),
        Projection::Media => Err(WorkflowObservationFailure::MediaType),
        Projection::Decode => Ok(decode_workflow_count_body(observed.body(), limits)?),
    }
}
}
