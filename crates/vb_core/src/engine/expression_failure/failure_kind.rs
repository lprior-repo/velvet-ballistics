#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FailureKind {
    IntegerOverflow,
    DivisionByZero,
    Operand,
    Fatal,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (kind != FailureKind::Fatal),
))]
pub(super) const fn ordinary_expression(kind: FailureKind) -> bool {
    matches!(
        kind,
        FailureKind::IntegerOverflow | FailureKind::DivisionByZero | FailureKind::Operand
    )
}
