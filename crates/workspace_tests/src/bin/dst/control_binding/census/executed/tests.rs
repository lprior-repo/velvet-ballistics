use super::super::manifest::{assign, parse};
use super::Executed;

const REVISION: &str = "0123456789abcdef0123456789abcdef01234567";
const VALID: &str = "alpha\ta/x.rs::f\nbeta\tb/y.rs::g\n";

#[test]
fn duplicate_pair_is_rejected_even_when_nonadjacent() {
    let text = format!("measured\t{REVISION}\n{VALID}alpha\ta/x.rs::f\n");
    assert!(
        matches!(Executed::parse(&text), Err(error) if error.contains("repeats a/x.rs::f for alpha"))
    );
}

#[test]
fn revision_requires_exactly_forty_hex_digits() {
    for revision in [
        "0123456789abcdef0123456789abcdef0123456",
        "0123456789abcdef0123456789abcdef012345678",
        "0123456789abcdef0123456789abcdef0123456g",
    ] {
        let text = format!("measured\t{revision}\n{VALID}");
        assert!(
            matches!(Executed::parse(&text), Err(error) if error.contains("commit")),
            "{revision}"
        );
    }
}

#[test]
fn empty_or_extra_fields_are_not_ledger_entries() {
    for row in [
        "\ta/x.rs::f",
        "alpha\t",
        "alpha\ta/x.rs::f\textra",
        "alpha\t   ",
    ] {
        let text = format!("measured\t{REVISION}\n{VALID}{row}\n");
        assert!(Executed::parse(&text).is_err(), "accepted {row:?}");
    }
}

#[test]
fn stale_selectors_and_cross_target_evidence_cannot_hide_behind_valid_hits() -> Result<(), String> {
    let rows =
        parse("a/\tbound\tDriveBudget\talpha\t-\t1\t-\nb/\tbound\tDriveBudget\tbeta\t-\t1\t-\n")?;
    let ids = [
        ("a/x.rs::f".into(), "f".into()),
        ("b/y.rs::g".into(), "g".into()),
    ];
    let assigned = assign(&rows, &ids)?;
    let header = format!("measured\t{REVISION}\n{VALID}");
    Executed::parse(&header)?.verify(&rows, &assigned)?;
    for extra in [
        "retired\ta/x.rs::f",
        "alpha\tb/y.rs::g",
        "alpha\ta/x.rs::gone",
    ] {
        let text = format!("{header}{extra}\n");
        let ledger = Executed::parse(&text)?;
        let error = ledger
            .verify(&rows, &assigned)
            .err()
            .ok_or_else(|| format!("accepted {extra}"))?;
        if !error.contains("3 entries, but only 2") {
            return Err(format!("{extra}: unexpected refusal: {error}"));
        }
    }
    Ok(())
}
