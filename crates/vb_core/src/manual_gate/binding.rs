use super::GateDigest;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateBinding {
    pub artifact_digest: GateDigest,
    pub policy_digest: GateDigest,
    pub input_digest: GateDigest,
    pub attempt: u16,
}

impl GateBinding {
    #[must_use]
    pub fn is_valid(&self) -> bool {
        super::gate_identity::binding(
            self.is_zero_digest(self.artifact_digest),
            self.is_zero_digest(self.policy_digest),
            self.is_zero_digest(self.input_digest),
            self.attempt != 0,
        )
    }

    fn is_zero_digest(&self, digest: GateDigest) -> bool {
        digest.as_bytes() == [0; 32]
    }
}
