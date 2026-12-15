#![forbid(unsafe_code)]

#[cfg(test)]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;

include!("admission_evidence_integration/chunk_001.rs");
include!("admission_evidence_integration/chunk_002.rs");
include!("admission_evidence_integration/chunk_003.rs");
include!("admission_evidence_integration/chunk_004.rs");
