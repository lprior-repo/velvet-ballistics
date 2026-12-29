#![forbid(unsafe_code)]

// Only the three stable wire IDs that carried tickets before fencing may
// enter this decoder. In particular, 33 is StepSucceeded, not a ticket.
pub(super) const fn eligible(envelope: u16, tag: u16) -> bool {
    matches!(envelope, 32 | 34 | 35) && tag == envelope
}

#[cfg(kani)]
#[kani::proof]
fn stable_ticket_fallback_exact() {
    let envelope: u16 = kani::any();
    let tag: u16 = kani::any();
    let expected = matches!((envelope, tag), (32, 32) | (34, 34) | (35, 35));
    assert_eq!(eligible(envelope, tag), expected);
}
