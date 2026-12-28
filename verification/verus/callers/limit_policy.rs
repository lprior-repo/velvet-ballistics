const CALLS: [&str; 4] = ["limit_policy::bounded", "limit_policy::deadline", "limit_policy::on_time", "limit_policy::fits"];

#[path = "crates/vb_http/src/limits.rs"]
mod limits {
impl HttpLimits {
    pub fn new(
        body_bytes: usize,
        header_bytes: usize,
        deadline: Duration,
    ) -> Result<Self, RequestRejection> {
        if !crate::limit_policy::bounded(body_bytes, MAX_BODY_BYTES)
            || !crate::limit_policy::bounded(header_bytes, MAX_HEADER_BYTES)
            || !crate::limit_policy::deadline(deadline.as_nanos())
        {
            return Err(RequestRejection::Limits);
        }
        Ok(Self {
            body_bytes,
            header_bytes,
            deadline,
        })
    }
}
}

#[path = "crates/vb_http/src/decode/limits.rs"]
mod decode_limits {
impl DecodeLimits {
    pub fn new(
        body_bytes: usize,
        depth: usize,
        nodes: usize,
        string_bytes: usize,
    ) -> Result<Self, DecodeError> {
        if !crate::limit_policy::bounded(body_bytes, MAX_INPUT_BYTES)
            || !crate::limit_policy::bounded(depth, MAX_DEPTH)
            || !crate::limit_policy::bounded(nodes, MAX_INPUT_BYTES)
            || !crate::limit_policy::bounded(string_bytes, MAX_INPUT_BYTES)
        {
            return Err(DecodeError::InvalidLimits);
        }
        Ok(Self {
            body_bytes,
            depth,
            nodes,
            string_bytes,
        })
    }
}
}

#[path = "crates/vb_http/src/lib.rs"]
mod http {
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
}

#[path = "crates/vb_http/src/observation.rs"]
mod observation {
fn validate_capture(headers: &HeaderMap) -> Result<(), AttemptFailure> {
    if headers.len() > MAX_OBSERVED_HEADERS {
        return Err(AttemptFailure::HeaderLimit);
    }
    let mut total = 0_usize;
    for (name, value) in headers.iter().take(MAX_OBSERVED_HEADERS) {
        total = total
            .checked_add(name.as_str().len())
            .and_then(|size| size.checked_add(value.as_bytes().len()))
            .ok_or(AttemptFailure::HeaderLimit)?;
        if !crate::limit_policy::fits(total, MAX_OBSERVED_HEADER_BYTES) {
            return Err(AttemptFailure::HeaderLimit);
        }
        if !value
            .as_bytes()
            .iter()
            .all(|byte| *byte == b'\t' || (b' '..=b'~').contains(byte))
        {
            return Err(AttemptFailure::Transport);
        }
    }
    Ok(())
}
fn copy_field(text: &str) -> Result<String, AttemptFailure> {
    if !crate::limit_policy::fits(text.len(), MAX_OBSERVED_HEADER_BYTES) {
        return Err(AttemptFailure::HeaderLimit);
    }
    let mut owned = String::new();
    owned
        .try_reserve_exact(text.len())
        .map_err(|_| AttemptFailure::Resources)?;
    owned.push_str(text);
    Ok(owned)
}
}
