use super::{
    FoldValue::{Bool, Count},
    compile_fold,
    fold::{Range, predicate},
};
const COUNT: &str = include_str!("../../examples/dense/count.vl");
const ALL: &str = include_str!("../../examples/dense/all.vl");
const ANY: &str = include_str!("../../examples/dense/any.vl");

#[test]
fn reference_tables() -> Result<(), &'static str> {
    let mut lines = include_str!("../../examples/dense/fold-vectors.txt").lines();
    for op in ["==", "!=", "<", "<=", ">", ">="] {
        for k in 0..=64 {
            let formula = format!("x{op}{k}");
            let mask = predicate(&formula)?;
            let expected = format!("{formula} {mask:017x}");
            if lines.next() != Some(expected.as_str()) {
                return Err("CEL mismatch");
            }
        }
    }
    check_dhall(lines)
}
fn check_dhall(mut lines: std::str::Lines<'_>) -> Result<(), &'static str> {
    for source in [COUNT, ALL, ANY] {
        let v = compile_fold(source.as_bytes())?.execute(&[2, 1, 0])?;
        let expected = match v {
            Count(n) => format!("fold {n}"),
            Bool(b) => format!("fold {b}"),
        };
        if lines.next() != Some(expected.as_str()) {
            return Err("Dhall mismatch");
        }
    }
    if lines.next().is_some() {
        return Err("extra vector");
    }
    Ok(())
}

#[test]
fn laws_and_limits() -> Result<(), &'static str> {
    for (src, seed) in [(COUNT, Count(0)), (ALL, Bool(true)), (ANY, Bool(false))] {
        let plan = compile_fold(src.as_bytes())?;
        if plan.execute(&[])? != seed {
            return Err("wrong identity");
        }
        for bytes in [&[0, 65][..], &[200, 1], &[1, 2, 200]] {
            if plan.execute(bytes) != Err("E_DOMAIN") {
                return Err("skipped invalid item");
            }
        }
    }
    let plan = compile_fold(COUNT.as_bytes())?;
    if plan.execute(&vec![64; 1_000_000])? != Count(1_000_000) {
        return Err("wrong count");
    }
    if plan.execute(&vec![0; 1_000_001]) != Err("E_ITEMS") {
        return Err("missing cap");
    }
    Ok(())
}

#[test]
fn reject_implicit_authority() -> Result<(), &'static str> {
    for (from, to) in [
        ("x>0", "x>00"),
        ("x>0", "x>+0"),
        ("x>0", "true||now()"),
        ("x>0", "env.secret"),
        ("x>0", "x>65"),
        ("a+1", "a*64"),
        ("a+1", "task(x)"),
        ("0..64", "0..65"),
        ("0..64", "7..6"),
        ("0..64", "0..064"),
        ("1000000", "1000001"),
        ("acc=u32", "acc=bool"),
        ("seed=0", "seed=false"),
        ("seed=0", "seed=4294967295"),
    ] {
        if compile_fold(COUNT.replace(from, to).as_bytes()).is_ok() {
            return Err("accepted invalid fold");
        }
    }
    Ok(())
}
#[test]
fn accumulator_is_typed() -> Result<(), &'static str> {
    if compile_fold(ALL.replace("true", "0").as_bytes()).is_ok() {
        return Err("seed");
    }
    Ok(())
}

const CASES: [Range; 6] = [
    Range(0, 64),
    Range(0, 0),
    Range(1, 64),
    Range(3, 7),
    Range(4, 8),
    Range(64, 255),
];
#[test]
fn meet_laws() -> Result<(), &'static str> {
    for a in CASES {
        if a.meet(a) != Some(a) {
            return Err("idempotence");
        }
        for b in CASES {
            if a.meet(b) != b.meet(a) {
                return Err("commutativity");
            }
            for c in CASES {
                let lhs = a.meet(b).and_then(|v| v.meet(c));
                let rhs = b.meet(c).and_then(|v| a.meet(v));
                if lhs != rhs {
                    return Err("associativity");
                }
            }
        }
    }
    Ok(())
}
#[test]
fn tightening() -> Result<(), &'static str> {
    let plan = compile_fold(COUNT.replace("0..64", "3..7").as_bytes())?;
    if plan.execute(&[2]) != Err("E_DOMAIN") || plan.execute(&[3, 7])? != Count(2) {
        return Err("constraint widening");
    }
    Ok(())
}

#[test]
fn full_domain_and_invalid_interior() -> Result<(), &'static str> {
    let bytes: Vec<u8> = (0..=64).collect();
    for (src, expected) in [(COUNT, Count(64)), (ALL, Bool(false)), (ANY, Bool(true))] {
        let plan = compile_fold(src.as_bytes())?;
        if plan.execute(&bytes)? != expected {
            return Err("domain endpoints");
        }
        let mut large = vec![1; 1_000_000];
        *large.first_mut().ok_or("empty")? = 0;
        *large.get_mut(500_000).ok_or("short")? = 65;
        if plan.execute(&large) != Err("E_DOMAIN") {
            return Err("invalid interior");
        }
    }
    Ok(())
}

#[test]
fn review_to_fold_partial_window() -> Result<(), &'static str> {
    let source = include_str!("../../examples/dense/review.vl").replace("conc=10000", "conc=2");
    let map = super::compile_batch(source.as_bytes())?;
    let mut decisions = [0; 3];
    let input = include_bytes!("../../examples/dense/rounds.rows");
    let work = map.execute(input, &mut decisions)?;
    if work != 11 || decisions != [2, 1, 0] {
        return Err("window drift");
    }
    for (src, expected) in [(COUNT, Count(2)), (ALL, Bool(false)), (ANY, Bool(true))] {
        if compile_fold(src.as_bytes())?.execute(&decisions)? != expected {
            return Err("aggregate drift");
        }
    }
    Ok(())
}

#[test]
fn closed_fold_contract() {
    for source in [
        ALL.replace("seed=true", "seed=false"),
        COUNT.replace("sets=[]", "sets=[] effects=[io]"),
        COUNT.replace("0..64", "2..1"),
    ] {
        assert!(compile_fold(source.as_bytes()).is_err());
    }
}
