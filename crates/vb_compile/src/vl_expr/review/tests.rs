use super::{HEAD, MIDDLE, ReviewBounds, TAIL, check_review, prefix_step};

fn source(n: &str, c: &str, r: &str) -> String {
    format!("{HEAD}{n} conc={c}{MIDDLE}{r}{TAIL}")
}

#[test]
fn full_review() {
    let workflow = source("1000000", "10000", "8");
    let expected = ReviewBounds {
        max_items: 1_000_000,
        concurrency: 10_000,
        rounds: 8,
        body_visits: 8_000_000,
        fold_steps: 1_000_000,
        iterations: 9_000_000,
    };
    assert_eq!(check_review(&workflow, 9_000_000), Ok(expected));
    assert_eq!(check_review(&workflow, 8_999_999), Err("E_WORK"));
}

#[test]
fn singleton_and_largest_round_count() {
    let single = source("1", "1", "1");
    assert!(check_review(&single, 2).is_ok());
    assert_eq!(check_review(&single, 1), Err("E_WORK"));
    let wide = source("1000000", "1", "64");
    assert!(check_review(&wide, 65_000_000).is_ok());
    assert_eq!(check_review(&wide, 64_999_999), Err("E_WORK"));
}

#[test]
fn reject_bad_digits() {
    for bad in [
        "",
        "0",
        "01",
        "+1",
        "-1",
        "1 ",
        "1_0",
        "١",
        "4294967296",
        "99999999999",
    ] {
        assert!(check_review(&source(bad, "1", "1"), u64::MAX).is_err());
        assert!(check_review(&source("10", bad, "1"), u64::MAX).is_err());
        assert!(check_review(&source("10", "1", bad), u64::MAX).is_err());
    }
}

#[test]
fn reject_overstated_ceiling() {
    for (n, c, r) in [
        ("1000001", "1", "1"),
        ("10001", "10001", "1"),
        ("1", "2", "1"),
        ("1", "1", "65"),
    ] {
        assert!(check_review(&source(n, c, r), u64::MAX).is_err());
    }
}

#[test]
fn reject_program_changes() {
    let workflow = source("7", "4", "3");
    for (old, new) in [
        ("i=in.i+1", "i=in.i+2"),
        ("get(in.rows,in.i)", "get(in.rows,in.i+1)"),
        ("ifelse(x,a+1,a)", "ifelse(x,a+2,a)"),
        ("until=(carry.approved)", "until=(!carry.approved)"),
        ("exhausted=return", "exhausted=fail"),
        ("tol_cnt=0", "tol_cnt=1"),
        ("mode=lane", "mode=child_run"),
        ("sink collect", "sink bogus"),
        ("\n", "\r\n"),
    ] {
        assert!(check_review(&workflow.replace(old, new), u64::MAX).is_err());
    }
    assert!(check_review(workflow.trim_end(), u64::MAX).is_err());
    assert!(check_review(&format!("{workflow}\n"), u64::MAX).is_err());
    assert_eq!(check_review(&"x".repeat(4097), u64::MAX), Err("E_SIZE"));
}

#[test]
fn insufficient_affine_claim_is_rejected() {
    assert_eq!(prefix_step(7, 3, 21, 28), Ok(()));
    assert_eq!(prefix_step(7, 3, 20, 28), Err("E_UNPROVED"));
    assert_eq!(prefix_step(7, 3, 21, 27), Err("E_UNPROVED"));
    assert_eq!(prefix_step(7, 3, u64::MAX, 28), Err("E_OVERFLOW"));
}
