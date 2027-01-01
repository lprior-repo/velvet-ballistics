use super::{BTreeMap, Ty, check, check_output};
use crate::lattice::Constraint;

type Test = Result<(), &'static str>;

fn scores() -> BTreeMap<String, Ty> {
    let row = Ty::Record(BTreeMap::from([
        ("ok".into(), Ty::Bool),
        ("score".into(), Ty::Int(0, 100)),
    ]));
    BTreeMap::from([
        ("in.rows".into(), Ty::List(Box::new(row), 0, 100)),
        ("in.limit".into(), Ty::Int(0, 100)),
    ])
}

const SUM: &str = "fold(in.rows.filter(x,x.ok&&x.score>=in.limit).map(x,x.score),0,a+x)";

#[test]
fn sum_preserves_both_bounds() -> Test {
    let env = scores();
    let host = Constraint::integer(0, 10000);
    let result = check_output(SUM, &env, &host, "int&>=0&<=10000")?;
    assert_eq!(result, Ty::Int(0, 10000));
    for bad in ["int&>=0&<=9999", "int&>=0&<=10001", "int&>10000"] {
        assert!(check_output(SUM, &env, &host, bad).is_err());
    }
    Ok(())
}

#[test]
fn conditional_labels() -> Test {
    let env = BTreeMap::from([("v.points".into(), Ty::Int(0, 10000))]);
    let policy = Constraint::labels(&["hold", "ship"])?;
    let labels = "\"hold\"|\"ship\"";
    let good = "v.points>=80?\"ship\":\"hold\"";
    let wrong = "v.points>=80?\"skip\":\"hold\"";
    assert_eq!(check_output(good, &env, &policy, labels)?, Ty::Text(4, 4));
    assert!(check_output(wrong, &env, &policy, labels).is_err());
    Ok(())
}

#[test]
fn count_a_million_without_expansion() -> Test {
    let list = Ty::List(Box::new(Ty::Bool), 0, 1_000_000);
    let env = BTreeMap::from([("v.answers".into(), list)]);
    let body = "fold(v.answers,0,ifelse(x,a+1,a))";
    assert_eq!(check(body, &env)?, Ty::Int(0, 1_000_000));
    assert!(check("fold(v.answers,0,ifelse(x,a+1,true))", &env).is_err());
    Ok(())
}

#[test]
fn predicate_scope() -> Test {
    let env = scores();
    let b = "in.rows.all(x,x.ok)&&in.rows.exists(x,x.score>=in.limit)?100:0";
    let c = "in.rows.exists_one(x,x.score>=in.limit)?in.rows.size():0";
    for input in [b, c] {
        assert_eq!(check(input, &env)?, Ty::Int(0, 100));
    }
    for bad in ["x", "in.rows.filter(x,x.score)", "in.rows.all(x,send(x))"] {
        assert!(check(bad, &env).is_err());
    }
    Ok(())
}
