use super::{END, HEAD, LOOP, MIDDLE, START, TAIL, expand_review};

const DEFAULT: &str = "fn reviews(in:Jobs)->Summary[600s,134217728]{
  in.rows|>map_lane(max:1000000,conc:10000,fail:0,pct:0){
    loop(max:8,exhaust:return){step_review}|>approved
  }|>fold(0,ifelse(x,a+1,a))
}
";

fn pipeline(n: &str, c: &str, r: &str) -> String {
    format!("{START}{n},conc:{c}{LOOP}{r}{END}")
}

#[test]
fn preserves_all_three_limits() {
    let expected = format!("{HEAD}1000000 conc=10000{MIDDLE}8{TAIL}");
    assert_eq!(expand_review(DEFAULT), Ok(expected));
    for (n, c, r) in [
        ("1", "1", "1"),
        ("23", "7", "4"),
        ("1000000", "10000", "64"),
    ] {
        let expected = format!("{HEAD}{n} conc={c}{MIDDLE}{r}{TAIL}");
        assert_eq!(expand_review(&pipeline(n, c, r)), Ok(expected));
    }
}

#[test]
fn requires_canonical_positive_decimals() {
    for bad in ["", "0", "01", " 1", "+1", "-1", "١", "1_0", "4294967296"] {
        assert!(expand_review(&pipeline(bad, "1", "1")).is_err());
        assert!(expand_review(&pipeline("10", bad, "1")).is_err());
        assert!(expand_review(&pipeline("10", "1", bad)).is_err());
    }
}

#[test]
fn checks_lowered_bounds() {
    for (n, c, r) in [
        ("1000001", "1", "1"),
        ("1000000", "10001", "1"),
        ("1", "2", "1"),
        ("2", "1", "65"),
    ] {
        assert!(expand_review(&pipeline(n, c, r)).is_err());
    }
}

#[test]
fn rejects_changes_to_fixed_syntax() {
    for (old, new) in [
        ("\n", "\r\n"),
        ("  in", " in"),
        ("600s", "601s"),
        ("fail:0", "fail:1"),
        ("pct:0", "pct:1"),
        ("exhaust:return", "exhaust:fail"),
        ("step_review", "other"),
        ("approved", "accepted"),
        ("a+1", "a+2"),
        (",conc:", ",conc:1,conc:"),
    ] {
        assert!(expand_review(&DEFAULT.replace(old, new)).is_err());
    }
    assert!(expand_review(DEFAULT.trim_end()).is_err());
    assert!(expand_review(&format!("{DEFAULT}\n")).is_err());
    assert_eq!(expand_review(&"x".repeat(257)), Err("E_SIZE"));
}
