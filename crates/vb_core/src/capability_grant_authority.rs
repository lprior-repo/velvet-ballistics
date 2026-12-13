use crate::manual_gate::GateDigest;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ScopedGrantAuthority {
    TrustedNonGate,
    BoundGate {
        receipt_digest: GateDigest,
    },
    #[default]
    Untrusted,
}
