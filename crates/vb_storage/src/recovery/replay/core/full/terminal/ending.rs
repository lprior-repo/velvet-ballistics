#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(ok => ensures
    ok == (terminal && match attempt { Some(n) => n == current, None => current == 1 }),
))]
pub(super) fn eligible(terminal: bool, attempt: Option<u16>, current: u16) -> bool {
    let row = match attempt {
        Some(n) => n,
        None => 1,
    };
    terminal && row == current
}
