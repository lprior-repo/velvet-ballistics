#[path = "../src/recovery/image/envelope.rs"]
mod envelope;
use envelope::{Head, Refusal, body_end};

fn check(header: u64, body: u64, footer: u64, total: u64, limit: u64) -> Result<u64, Refusal> {
    let ours = Head {
        format: 1,
        rules: 1,
        body: 0,
    };
    body_end(Head { body, ..ours }, ours, total, limit, header, footer)
}

#[test]
fn exact_size_returns_the_body_boundary_not_the_end_of_the_digest() {
    assert_eq!(check(14, 7, 32, 53, 53), Ok(21));
    assert_eq!(check(14, 7, 32, 52, 53), Err(Refusal::Length));
    assert_eq!(check(14, 7, 32, 54, 54), Err(Refusal::Length));
    assert_eq!(check(14, 7, 32, 54, 53), Err(Refusal::TooLarge));
}

#[test]
fn neither_addition_can_wrap_into_an_apparently_exact_length() {
    let max = u64::MAX;
    assert_eq!(check(1, max - 2, 1, max, max), Ok(max - 1));
    assert_eq!(check(1, max, 1, 1, max), Err(Refusal::Length));
    assert_eq!(check(1, max - 1, 1, 0, max), Err(Refusal::Length));
    assert_eq!(check(1, max, 1, 1, 0), Err(Refusal::TooLarge));
}
