//   - `QueueCapacity` (production newtype, capacity > 0)
//                                   <- crates/vb_ipc/src/bounded.rs:10
//   - `QueueCapacity::new`          <- crates/vb_ipc/src/bounded.rs:13-15
//   - `MaxPayloadBytes` (production newtype, capacity > 0)
//                                   <- crates/vb_ipc/src/bounded.rs:24
//   - `MaxPayloadBytes::new`        <- crates/vb_ipc/src/bounded.rs:32-34
//   - `MaxPayloadBytes::DEFAULT`    <- crates/vb_ipc/src/bounded.rs:27-30
//   - `BoundedPayload::new`         <- crates/vb_ipc/src/bounded.rs:45-53
//   - `IpcError::Full`              <- crates/vb_ipc/src/error.rs:11
//   - `IpcError::PayloadTooLarge`   <- crates/vb_ipc/src/error.rs:15-16
//   - `MemoryIngress::bounded`      <- crates/vb_ipc/src/ingress.rs:66-69
//   - `MemoryIngress::try_submit`   <- crates/vb_ipc/src/ingress.rs:78-80, 107-112
//   - `MemoryIngress::len`          <- crates/vb_ipc/src/ingress.rs:91-93
//   - `MemoryIngress::is_empty`     <- crates/vb_ipc/src/ingress.rs:96-98
//   - `QueueCapacity`                          <- crates/vb_ipc/src/bounded.rs:10
//   - `QueueCapacity::new`                     <- crates/vb_ipc/src/bounded.rs:13-15
//   - `MaxPayloadBytes`                        <- crates/vb_ipc/src/bounded.rs:24
//   - `MaxPayloadBytes::new`                   <- crates/vb_ipc/src/bounded.rs:32-34
//   - `MaxPayloadBytes::DEFAULT`               <- crates/vb_ipc/src/bounded.rs:27-30
//   - `BoundedPayload::new`                    <- crates/vb_ipc/src/bounded.rs:45-53
//   - `IpcError::Full`                         <- crates/vb_ipc/src/error.rs:11
//   - `IpcError::PayloadTooLarge { .. }`       <- crates/vb_ipc/src/error.rs:15-16
//   - `MemoryIngress::bounded`                 <- crates/vb_ipc/src/ingress.rs:66-69
//   - `MemoryIngress::try_submit`              <- crates/vb_ipc/src/ingress.rs:78-80, 107-112
//   - `MemoryIngress::len`                     <- crates/vb_ipc/src/ingress.rs:91-93
//   - `MemoryIngress::is_empty`                <- crates/vb_ipc/src/ingress.rs:96-98
#[path = "extern_ipc_capacity_bounds.rs"]
mod production;

pub use production::{
    MirrorBoundedPayload, MirrorIpcError, MirrorMaxPayloadBytes, MirrorMemoryIngress,
    MirrorQueueCapacity,
};

use vstd::prelude::*;

verus! {

// `crates/vb_ipc/src/bounded.rs:27-30` (= `1_048_576`). Declared
#[allow(non_upper_case_globals)]
pub const SPEC_MAX_PAYLOAD_BYTES_DEFAULT: usize = 1_048_576;

#[allow(non_upper_case_globals)]
pub const SPEC_MAX_PAYLOAD_BYTES: MirrorMaxPayloadBytes = MirrorMaxPayloadBytes {
    value: SPEC_MAX_PAYLOAD_BYTES_DEFAULT,
};

// constant at `crates/vb_ipc/src/bounded.rs:27-30` (= `1_048_576`).
#[allow(non_upper_case_globals)]
pub const spec_default_max_payload_bytes: usize = SPEC_MAX_PAYLOAD_BYTES_DEFAULT;

pub open spec fn max_payload_bytes_default() -> int {
    SPEC_MAX_PAYLOAD_BYTES_DEFAULT as int
}

//   at bounded.rs:10 which enforces the same invariant via the
pub open spec fn valid_capacity(capacity: int) -> bool {
    capacity > 0
}

//   (production `MemoryIngress::len` at ingress.rs:91-93), which
pub open spec fn len_within_capacity(len: int, capacity: int) -> bool {
    0 <= len && len <= capacity && valid_capacity(capacity)
}

pub open spec fn remaining_capacity(len: int, capacity: int) -> int {
    capacity - len
}

//   (mirroring production `submit_to_sender` at ingress.rs:107-112
pub open spec fn is_full(len: int, capacity: int) -> bool {
    len_within_capacity(len, capacity) && len == capacity
}

// production mirror of `submit_to_sender` at ingress.rs:107-112:
pub open spec fn spec_try_submit_result(len: int, capacity: int) -> (int, int) {
    if len < capacity {
        (0int, len + 1)
    } else if len == capacity {
        (1int, len)
    } else {
        (2int, len)
    }
}

pub open spec fn spec_try_submit_succeeded(len: int, capacity: int) -> bool {
    len < capacity
}

pub open spec fn spec_try_submit_full_error(len: int, capacity: int) -> bool {
    len >= capacity
}

// at `crates/vb_ipc/src/bounded.rs:13-15`. The production wrapper
pub assume_specification[ MirrorQueueCapacity::new ](value: usize) -> (capacity:
    MirrorQueueCapacity)
    ensures
        capacity.value as int == value as int,
;

// at `crates/vb_ipc/src/bounded.rs:32-34`.
pub assume_specification[ MirrorMaxPayloadBytes::new ](value: usize) -> (max: MirrorMaxPayloadBytes)
    ensures
        max.value as int == value as int,
;

// `crates/vb_ipc/src/bounded.rs:45-53`:
pub assume_specification[ MirrorBoundedPayload::new ](
    payload_len: usize,
    max: MirrorMaxPayloadBytes,
) -> (r: Result<MirrorBoundedPayload, MirrorIpcError>)
    ensures
        match r {
            Ok(p) => p.bytes_len as int == payload_len as int && payload_len as int
                <= max.value as int,
            Err(MirrorIpcError::PayloadTooLarge { actual, limit }) => actual as int
                == payload_len as int && limit as int == max.value as int && payload_len as int
                > max.value as int,
            Err(_) => false,
        },
;

// -> Self` at `crates/vb_ipc/src/ingress.rs:66-69`:
pub assume_specification[ MirrorMemoryIngress::bounded ](capacity: MirrorQueueCapacity) -> (ingress:
    MirrorMemoryIngress)
    ensures
        ingress.capacity as int == capacity.value as int,
        ingress.len as int == 0,
        valid_capacity(ingress.capacity as int),
;

// `crates/vb_ipc/src/ingress.rs:78-80`, which delegates to
// `submit_to_sender` at ingress.rs:107-112:
pub assume_specification[ MirrorMemoryIngress::try_submit ](
    ingress: &mut MirrorMemoryIngress,
) -> (r: Result<(), MirrorIpcError>)
    requires
        len_within_capacity(old(ingress).len as int, old(ingress).capacity as int),
    ensures
        match r {
            Ok(_) => {
                &&& final(ingress).len as int == old(ingress).len as int + 1
                &&& final(ingress).capacity as int == old(ingress).capacity as int
                &&& len_within_capacity(final(ingress).len as int, final(ingress).capacity as int)
            },
            Err(MirrorIpcError::Full) => {
                &&& final(ingress).len as int == old(ingress).len as int
                &&& final(ingress).capacity as int == old(ingress).capacity as int
                &&& old(ingress).len as int == old(ingress).capacity as int
            },
            Err(MirrorIpcError::Disconnected) => {
                &&& final(ingress).len as int == old(ingress).len as int
                &&& final(ingress).capacity as int == old(ingress).capacity as int
            },
            Err(_) => false,
        },
        r is Ok <==> spec_try_submit_succeeded(
            old(ingress).len as int,
            old(ingress).capacity as int,
        ),
;

// `crates/vb_ipc/src/ingress.rs:91-93`:
pub assume_specification[ MirrorMemoryIngress::len ](ingress: &MirrorMemoryIngress) -> (r: usize)
    ensures
        r as int == ingress.len as int,
        len_within_capacity(r as int, ingress.capacity as int),
;

// `crates/vb_ipc/src/ingress.rs:96-98`:
pub assume_specification[ MirrorMemoryIngress::is_empty ](ingress: &MirrorMemoryIngress) -> (r:
    bool)
    ensures
        r == (ingress.len == 0),
        r ==> ingress.len as int == 0,
        !r ==> ingress.len as int > 0,
;

pub proof fn capacity_nonzero(capacity: int)
    requires
        valid_capacity(capacity),
    ensures
        capacity > 0,
{
    assert(valid_capacity(capacity));
}

pub proof fn len_le_capacity(len: int, capacity: int)
    requires
        len_within_capacity(len, capacity),
    ensures
        len <= capacity,
        len >= 0,
{
    assert(len_within_capacity(len, capacity));
}

pub proof fn remaining_capacity_no_underflow(len: int, capacity: int)
    requires
        len_within_capacity(len, capacity),
    ensures
        remaining_capacity(len, capacity) >= 0,
{
    assert(len <= capacity);
    assert(remaining_capacity(len, capacity) == capacity - len);
}

pub proof fn enqueue_preserves_bound_when_not_full(len: int, capacity: int)
    requires
        len_within_capacity(len, capacity),
        len < capacity,
    ensures
        len_within_capacity(len + 1, capacity),
{
    assert(0 <= len + 1);
    assert(len + 1 <= capacity);
    assert(valid_capacity(capacity));
}

pub proof fn full_maps_to_typed_error(len: int, capacity: int)
    requires
        is_full(len, capacity),
    ensures
        len == capacity,
        remaining_capacity(len, capacity) == 0,
{
    assert(is_full(len, capacity));
    assert(remaining_capacity(len, capacity) == capacity - len);
}

pub proof fn submit_ok_implies_not_full(len: int, capacity: int)
    requires
        len_within_capacity(len, capacity),
    ensures
        spec_try_submit_succeeded(len, capacity) == (len < capacity),
        spec_try_submit_full_error(len, capacity) == (len >= capacity),
{
    if len < capacity {
        assert(spec_try_submit_succeeded(len, capacity));
    } else {
        assert(!spec_try_submit_succeeded(len, capacity));
        assert(spec_try_submit_full_error(len, capacity));
    }
}

pub proof fn submit_full_implies_at_capacity(len: int, capacity: int)
    requires
        len_within_capacity(len, capacity),
        spec_try_submit_full_error(len, capacity),
    ensures
        len == capacity,
{
    assert(spec_try_submit_full_error(len, capacity));
    assert(len >= capacity);
    assert(len <= capacity);
}

pub proof fn submit_ok_preserves_bound(len: int, capacity: int)
    requires
        len_within_capacity(len, capacity),
        spec_try_submit_succeeded(len, capacity),
    ensures
        len_within_capacity(len + 1, capacity),
        spec_try_submit_succeeded(len + 1, capacity) == (len + 1 < capacity),
{
    assert(len < capacity);
    assert(len + 1 <= capacity);
    assert(len_within_capacity(len + 1, capacity));
}

pub proof fn submit_ok_increases_length(len: int, capacity: int)
    requires
        len_within_capacity(len, capacity),
        spec_try_submit_succeeded(len, capacity),
    ensures
        len + 1 > len,
        len + 1 <= capacity,
{
    assert(len < capacity);
    assert(len + 1 > len);
    assert(len + 1 <= capacity);
}

pub proof fn bounded_starts_empty(capacity: int)
    requires
        valid_capacity(capacity),
    ensures
        len_within_capacity(0, capacity),
{
    assert(0 <= 0);
    assert(0 <= capacity);
}

pub proof fn bounded_payload_ok(payload_len: int, max_value: int)
    requires
        payload_len >= 0,
        max_value >= 0,
        payload_len <= max_value,
    ensures
        spec_bounded_payload_result(payload_len, max_value) == 0,
{
    assert(payload_len <= max_value);
}

}
verus! {

pub open spec fn spec_bounded_payload_result(payload_len: int, max_value: int) -> int {
    if payload_len <= max_value {
        0int

    } else {
        1int

    }
}

pub fn exec_proof_queue_capacity_new(value: usize) -> (capacity: MirrorQueueCapacity)
    requires
        value > 0,
    ensures
        capacity.value as int == value as int,
        valid_capacity(capacity.value as int),
{
    let capacity = MirrorQueueCapacity::new(value);
    capacity
}

pub fn exec_proof_memory_ingress_bounded(capacity: usize) -> (ingress: MirrorMemoryIngress)
    requires
        capacity > 0,
    ensures
        ingress.capacity as int == capacity as int,
        ingress.len as int == 0,
        valid_capacity(ingress.capacity as int),
        len_within_capacity(ingress.len as int, ingress.capacity as int),
{
    let capacity = MirrorQueueCapacity::new(capacity);
    let ingress = MirrorMemoryIngress::bounded(capacity);
    ingress
}

pub fn exec_proof_submit_ok_increments_len(capacity: usize) -> (ingress: MirrorMemoryIngress)
    requires
        capacity > 0,
    ensures
        ingress.capacity as int == capacity as int,
        ingress.len as int == 1,
        len_within_capacity(ingress.len as int, ingress.capacity as int),
{
    let cap = MirrorQueueCapacity::new(capacity);
    let mut ingress = MirrorMemoryIngress::bounded(cap);
    let r = ingress.try_submit();
    match r {
        Ok(_) => {},
        Err(_) => {
            assert(false);
        },
    }
    ingress
}

pub fn exec_proof_submit_full_returns_err(capacity: usize) -> (r: Result<(), MirrorIpcError>)
    requires
        capacity > 0,
    ensures
        r is Err,
{
    let cap = MirrorQueueCapacity::new(capacity);
    let mut ingress = MirrorMemoryIngress::bounded(cap);
    let mut i: usize = 0;
    while i < capacity
        invariant
            ingress.len as int == i as int,
            ingress.capacity as int == capacity as int,
            len_within_capacity(ingress.len as int, ingress.capacity as int),
        decreases capacity - i,
    {
        let r = ingress.try_submit();
        match r {
            Ok(_) => {},
            Err(_) => {
                assert(false);
            },
        }
        i = i + 1;
    }
    let r = ingress.try_submit();
    r
}

pub fn exec_proof_len_returns_depth(capacity: usize) -> (depth: usize)
    requires
        capacity > 0,
    ensures
        depth as int == 1,
{
    let cap = MirrorQueueCapacity::new(capacity);
    let mut ingress = MirrorMemoryIngress::bounded(cap);
    let r = ingress.try_submit();
    match r {
        Ok(_) => {},
        Err(_) => {
            assert(false);
        },
    }
    let depth = ingress.len();
    depth
}

pub fn exec_proof_bounded_payload_ok(payload_len: usize, max: usize) -> (p: MirrorBoundedPayload)
    requires
        payload_len <= max,
    ensures
        p.bytes_len as int == payload_len as int,
{
    let max_mirror = MirrorMaxPayloadBytes::new(max);
    let r = MirrorBoundedPayload::new(payload_len, max_mirror);
    match r {
        Ok(p) => p,
        Err(_) => {
            assert(false);
            MirrorBoundedPayload { bytes_len: 0 }
        },
    }
}

pub fn exec_proof_bounded_payload_too_large(payload_len: usize, max: usize) -> (r: Result<
    MirrorBoundedPayload,
    MirrorIpcError,
>)
    requires
        payload_len > max,
    ensures
        match r {
            Err(MirrorIpcError::PayloadTooLarge { actual, limit }) => actual as int
                == payload_len as int && limit as int == max as int,
            _ => false,
        },
{
    let max_mirror = MirrorMaxPayloadBytes::new(max);
    let r = MirrorBoundedPayload::new(payload_len, max_mirror);
    r
}

}
fn main() {}
