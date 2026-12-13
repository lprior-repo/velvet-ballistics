// DRIFT POLICY: This file MUST be regenerated from the production
//   - `MirrorIpcError` (3-variant subset enum)        <- crates/vb_ipc/src/error.rs:8-36
//     - `Full`                                       <- crates/vb_ipc/src/error.rs:11
//     - `Disconnected`                               <- crates/vb_ipc/src/error.rs:13
//     - `PayloadTooLarge { actual, limit }`          <- crates/vb_ipc/src/error.rs:15-16
//   - `MirrorQueueCapacity` (struct)                 <- crates/vb_ipc/src/bounded.rs:10
//   - `MirrorQueueCapacity::new`                     <- crates/vb_ipc/src/bounded.rs:13-15
//   - `MirrorMaxPayloadBytes` (struct)               <- crates/vb_ipc/src/bounded.rs:24
//   - `MirrorMaxPayloadBytes::new`                   <- crates/vb_ipc/src/bounded.rs:32-34
//   - `MirrorBoundedPayload` (struct)                <- crates/vb_ipc/src/bounded.rs:41-43
//   - `MirrorBoundedPayload::new`                    <- crates/vb_ipc/src/bounded.rs:45-53
//   - `MirrorMemoryIngress` (struct)                 <- crates/vb_ipc/src/ingress.rs:59-62
//   - `MirrorMemoryIngress::bounded`                 <- crates/vb_ipc/src/ingress.rs:66-69
//   - `MirrorMemoryIngress::try_submit`              <- crates/vb_ipc/src/ingress.rs:78-80, 107-112
//   - `MirrorMemoryIngress::len`                     <- crates/vb_ipc/src/ingress.rs:91-93
//   - `MirrorMemoryIngress::is_empty`                <- crates/vb_ipc/src/ingress.rs:96-98
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

// Mirror of `crates/vb_ipc/src/error.rs:8-36` `IpcError` enum,
#[derive(Clone, Copy)]
pub enum MirrorIpcError {
    // Mirror of production `IpcError::Full` at `crates/vb_ipc/src/error.rs:12`.
    Full,
    // Mirror of production `IpcError::Disconnected` at `crates/vb_ipc/src/error.rs:14`.
    Disconnected,
    // at `crates/vb_ipc/src/error.rs:15-16`.
    PayloadTooLarge {
        actual: usize,
        limit: usize,
    },
}

// `crates/vb_ipc/src/bounded.rs:10`. The mirror preserves the
#[derive(Clone, Copy)]
pub struct MirrorQueueCapacity {
    pub value: usize,
}

impl MirrorQueueCapacity {
    // at `crates/vb_ipc/src/bounded.rs:13-15`.
    #[verifier::external]
    pub const fn new(value: usize) -> Self {
        Self { value }
    }
}

// `crates/vb_ipc/src/bounded.rs:24`.
#[derive(Clone, Copy)]
pub struct MirrorMaxPayloadBytes {
    pub value: usize,
}

impl MirrorMaxPayloadBytes {
    // at `crates/vb_ipc/src/bounded.rs:32-34`.
    #[verifier::external]
    pub const fn new(value: usize) -> Self {
        Self { value }
    }
}

// `crates/vb_ipc/src/bounded.rs:41-42`. The mirror tracks the byte
#[derive(Clone, Copy)]
pub struct MirrorBoundedPayload {
    pub bytes_len: usize,
}

impl MirrorBoundedPayload {
    // `crates/vb_ipc/src/bounded.rs:45-53`.
    #[verifier::external]
    pub fn new(payload_len: usize, max: MirrorMaxPayloadBytes) -> Result<Self, MirrorIpcError> {
        if payload_len > max.value {
            Err(MirrorIpcError::PayloadTooLarge {
                actual: payload_len,
                limit: max.value,
            })
        } else {
            Ok(Self {
                bytes_len: payload_len,
            })
        }
    }
}

// `crates/vb_ipc/src/ingress.rs:59-62`. The mirror reduces the
#[derive(Clone, Copy)]
pub struct MirrorMemoryIngress {
    // capacity (production at ingress.rs:67).
    pub capacity: usize,
    pub len: usize,
}

impl MirrorMemoryIngress {
    // at `crates/vb_ipc/src/ingress.rs:66-69`.
    #[verifier::external]
    pub fn bounded(capacity: MirrorQueueCapacity) -> Self {
        Self {
            capacity: capacity.value,
            len: 0,
        }
    }

    // `crates/vb_ipc/src/ingress.rs:78-80, 107-112`.
    #[verifier::external]
    pub fn try_submit(&mut self) -> Result<(), MirrorIpcError> {
        if self.len < self.capacity {
            self.len = self.len + 1;
            Ok(())
        } else {
            Err(MirrorIpcError::Full)
        }
    }

    // `crates/vb_ipc/src/ingress.rs:91-93`.
    #[verifier::external]
    pub fn len(&self) -> usize {
        self.len
    }

    // `crates/vb_ipc/src/ingress.rs:96-98`.
    #[verifier::external]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}
