use super::DecodeError;

pub(super) const MAX_INPUT_BYTES: usize = 1_048_576;
pub(super) const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct DecodeLimits {
    pub(super) body_bytes: usize,
    pub(super) depth: usize,
    pub(super) nodes: usize,
    pub(super) string_bytes: usize,
}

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
