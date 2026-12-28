#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Shape {
    Fits,
    NoSteps,
    StartOutside,
    OtherSize,
}

/// A frame needs a step to run and must start inside its own steps.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if steps == 0 { Shape::NoSteps } else if first >= steps { Shape::StartOutside } else { Shape::Fits }),
))]
pub(super) const fn fresh(first: u16, steps: u16) -> Shape {
    if steps == 0 {
        Shape::NoSteps
    } else if first >= steps {
        Shape::StartOutside
    } else {
        Shape::Fits
    }
}

/// A used frame may serve another run only when that run has the same size.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if steps == 0 { Shape::NoSteps } else if first >= steps { Shape::StartOutside }
        else if held_steps != steps || held_slots != slots { Shape::OtherSize } else { Shape::Fits }),
))]
pub(super) const fn reuse(
    first: u16,
    steps: u16,
    slots: u16,
    held_steps: u16,
    held_slots: u16,
) -> Shape {
    match fresh(first, steps) {
        Shape::Fits if held_steps != steps || held_slots != slots => Shape::OtherSize,
        shape => shape,
    }
}
