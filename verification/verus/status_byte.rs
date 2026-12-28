#[path = "../../crates/vb_storage/src/status_byte.rs"]
mod status_byte;

use status_byte::Header;
use vstd::prelude::*;

verus! {

/// In any stream of bytes, only 3 can be both a known header and an
/// admissible custom index state. Unknown headers retain their byte and
/// never collide with a reserved index code.
fn overlap(bytes: &[u8]) -> (cut: usize)
    ensures
        cut <= bytes@.len(),
        forall|k: int| 0 <= k < cut ==> bytes@[k] != 3,
        cut < bytes@.len() ==> bytes@[cut as int] == 3,
{
    let mut i = 0usize;
    while i < bytes.len()
        invariant
            i <= bytes@.len(),
            forall|k: int| 0 <= k < i ==> bytes@[k] != 3,
        decreases bytes@.len() - i,
    {
        let byte = bytes[i];
        let allowed = status_byte::index_status_allowed(true, byte, 3);
        match status_byte::header_status(byte) {
            Header::Unknown(raw) => { assert(raw == byte && allowed); }
            _ if allowed => return i,
            _ => {}
        }
        i += 1;
    }
    i
}

}
