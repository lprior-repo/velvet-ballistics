use super::*;
use std::slice::from_ref;
const FUEL: i64 = 2_000_000;

fn run(site: &Site, inv: &Invariant) -> Check<Certificate> {
    prove(from_ref(site), from_ref(inv), FUEL)
}

#[test]
fn canonical_d7_table_and_ordered_proofs() -> Check<()> {
    let (site, inv) = counting(i64::MAX)?;
    let c = run(&site, &inv)?;
    need(c.proof.count() == 11, "E_TEST")?;
    let prefix = b"\x09\0\0\0\x04\x07\0\0\0\x08symbolic\x07\0\0\0\x07affine1\x09\0\0\0\x01";
    need(c.wire.starts_with(prefix), "E_TEST")?;
    let mut wire = c.wire;
    verify(from_ref(&site), from_ref(&inv), FUEL, &wire)?;
    wire.push(0);
    need(
        verify(from_ref(&site), from_ref(&inv), FUEL, &wire).is_err(),
        "E_TEST",
    )?;
    wire.pop();
    let mut changed = inv.clone();
    changed.rows.reverse();
    need(
        verify(from_ref(&site), from_ref(&changed), FUEL, &wire).is_err(),
        "E_TEST",
    )?;
    *wire.last_mut().ok_or(BAD)? ^= 1;
    need(
        verify(from_ref(&site), from_ref(&inv), FUEL, &wire).is_err(),
        "E_TEST",
    )?;
    Ok(())
}

#[test]
fn no_self_justification_or_missing_incoming_edge() -> Check<()> {
    let (mut site, mut inv) = counting(9)?;
    inv.rows.push(vec![-1, 1]);
    need(run(&site, &inv).is_err(), "E_TEST")?;
    inv.rows.pop();
    site.bases.push(vec![vec![-10, 1]]);
    need(run(&site, &inv).is_err(), "E_TEST")?;
    site.bases = vec![vec![vec![-1, 0]]];
    need(run(&site, &inv).is_err(), "E_TEST")?;
    site.bases.clear();
    need(run(&site, &inv).is_err(), "E_TEST")?;
    Ok(())
}

#[test]
fn reject_stutter_increase_overshoot_and_false_exit() -> Check<()> {
    let (mut site, inv) = counting(9)?;
    for delta in [0, -1, 2] {
        site.cases = vec![(vec![8, -1], Outcome::Continue(vec![vec![delta, 1]]))];
        need(run(&site, &inv).is_err(), "E_TEST")?;
    }
    site.cases = vec![(vec![8, -1], Outcome::Continue(vec![vec![1, 1]]))];
    site.fallback = Outcome::Exit(vec![vec![-10, 1]]);
    need(run(&site, &inv).is_err(), "E_TEST")?;
    site.fallback = Outcome::Exit(vec![vec![-9, 1]]);
    run(&site, &inv)?;
    site.rank = Some(vec![0, -1]);
    need(run(&site, &inv).is_err(), "E_TEST")?;
    Ok(())
}

#[test]
fn simultaneous_accumulator_relation() -> Check<()> {
    let key = Key {
        address: [1, 2, 3],
        point: Point::Acc,
    };
    let variables = vec!["$k".to_owned(), "a".to_owned()];
    let inv = Invariant {
        key,
        variables: variables.clone(),
        rows: vec![
            vec![0, 1, 0],
            vec![8, -1, 0],
            vec![0, 2, -1],
            vec![0, -2, 1],
        ],
    };
    let mut site = Site {
        key,
        variables,
        bases: vec![vec![
            vec![0, 1, 0],
            vec![0, -1, 0],
            vec![0, 0, 1],
            vec![0, 0, -1],
        ]],
        rank: Some(vec![8, -1, 0]),
        cases: vec![(
            vec![7, -1, 0],
            Outcome::Continue(vec![vec![1, 1, 0], vec![2, 0, 1]]),
        )],
        fallback: Outcome::Exit(vec![vec![16, 0, -1], vec![-16, 0, 1]]),
    };
    run(&site, &inv)?;
    site.cases.insert(
        0,
        (
            vec![0, -1, 0],
            Outcome::Continue(vec![vec![1, 1, 0], vec![3, 0, 1]]),
        ),
    );
    need(run(&site, &inv).is_err(), "E_TEST")?;
    Ok(())
}

#[test]
fn canonical_scope_size_order_and_fuel() -> Check<()> {
    let (site, inv) = counting(9)?;
    let mut bad = inv.clone();
    bad.variables = vec!["$n".into()];
    need(run(&site, &bad).is_err(), "E_TEST")?;
    bad = inv.clone();
    bad.rows.push(vec![0]);
    need(run(&site, &bad).is_err(), "E_TEST")?;
    bad.rows = vec![vec![0, 1]; 257];
    need(run(&site, &bad).is_err(), "E_TEST")?;
    need(prove(from_ref(&site), &[], FUEL).is_err(), "E_TEST")?;
    need(prove(from_ref(&site), from_ref(&inv), 1).is_err(), "E_TEST")?;
    let mut later = site.clone();
    later.key.address = [0, 1, 0];
    let mut next = inv.clone();
    next.key = later.key;
    prove(
        &[site.clone(), later.clone()],
        &[inv.clone(), next.clone()],
        FUEL,
    )?;
    need(prove(&[later, site], &[next, inv], FUEL).is_err(), "E_TEST")?;
    Ok(())
}

#[test]
fn strict_complement_and_checked_substitution() -> Check<()> {
    need(complement(&[i64::MIN, 2])? == vec![i64::MAX, -2], "E_TEST")?;
    need(complement(&[1, i64::MIN]).is_err(), "E_TEST")?;
    let mut p = Proof::new(FUEL)?;
    need(
        substitute(&[0, 2], &[vec![0, i64::MAX]], &mut p).is_err(),
        "E_TEST",
    )?;
    let huge = vec![i64::MAX; 4];
    need(
        substitute(&huge, &vec![huge.clone(); 3], &mut p).is_err(),
        "E_TEST",
    )?;
    Ok(())
}

#[test]
fn decode_refuses_every_truncation_and_wrong_site() -> Check<()> {
    let (mut site, inv) = counting(19)?;
    let c = run(&site, &inv)?;
    verify_wire(from_ref(&site), FUEL, &c.wire)?;
    for (i, _) in c.wire.iter().enumerate() {
        let prefix = c.wire.get(..i).ok_or(BAD)?;
        need(
            verify_wire(from_ref(&site), FUEL, prefix).is_err(),
            "E_TEST",
        )?;
    }
    site.key.point = Point::Returned;
    need(
        verify_wire(from_ref(&site), FUEL, &c.wire).is_err(),
        "E_TEST",
    )?;
    let (other, _) = counting(20)?;
    need(
        verify_wire(from_ref(&other), FUEL, &c.wire).is_err(),
        "E_TEST",
    )?;
    Ok(())
}

#[test]
fn machine_limits_and_malformed_annotations() -> Check<()> {
    let mut p = Proof::new(FUEL)?;
    need(
        shape::bounds(&[1, 1], &[&[-i64::MAX, 1]], &mut p).is_err(),
        "E_TEST",
    )?;
    let (mut site, mut inv) = counting(9)?;
    inv.rows.push(vec![0, 0]);
    need(run(&site, &inv).is_err(), "E_TEST")?;
    inv.rows.pop();
    site.variables = vec!["$bogus".into()];
    inv.variables.clone_from(&site.variables);
    need(run(&site, &inv).is_err(), "E_TEST")?;
    Ok(())
}
