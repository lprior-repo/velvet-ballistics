#![forbid(unsafe_code)]

use bytes::Bytes;
use std::num::NonZeroUsize;

use crate::error::IpcError;

mod limits;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
pub struct QueueCapacity(NonZeroUsize);

impl QueueCapacity {
    pub const fn new(value: NonZeroUsize) -> Self {
        Self(value)
    }

    pub fn get(self) -> usize {
        self.0.get()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
pub struct MaxPayloadBytes(NonZeroUsize);

impl MaxPayloadBytes {
    pub const DEFAULT: Self = Self(match NonZeroUsize::new(1_048_576) {
        Some(value) => value,
        None => NonZeroUsize::MIN,
    });

    pub const fn new(value: NonZeroUsize) -> Self {
        Self(value)
    }

    pub const fn get(self) -> usize {
        self.0.get()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundedPayload(Bytes);

impl BoundedPayload {
    pub fn new(payload: Bytes, max: MaxPayloadBytes) -> Result<Self, IpcError> {
        limits::check(payload.len(), max.get())
            .map_err(|(actual, limit)| IpcError::PayloadTooLarge { actual, limit })?;
        Ok(Self(payload))
    }

    #[must_use]
    pub const fn bytes(&self) -> &Bytes {
        &self.0
    }
}

#[cfg(kani)]
#[kani::proof]
fn capacity_contract() {
    let requested: usize = kani::any();
    let Some(size) = NonZeroUsize::new(requested) else {
        return;
    };
    let limit = MaxPayloadBytes::new(size).get();
    let actual: usize = kani::any();
    kani::assert(
        QueueCapacity::new(size).get() == requested && limit == requested,
        "capacity constructors preserve nonzero limits",
    );
    kani::assert(
        MaxPayloadBytes::DEFAULT.get() == 1_048_576,
        "default payload cap is one MiB",
    );
    let check = limits::check(actual, limit);
    kani::assert(
        match check {
            Ok(()) => actual <= requested,
            Err((len, cap)) => actual > requested && len == actual && cap == requested,
        },
        "IPC payload limit and exact refusal",
    );
    kani::cover(
        actual == usize::MAX && limit == actual,
        "maximum payload exactly fits",
    );
    kani::cover(
        actual == usize::MAX && limit == 1,
        "maximum payload refused",
    );
}
