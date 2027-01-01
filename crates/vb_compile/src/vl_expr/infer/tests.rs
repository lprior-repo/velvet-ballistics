use super::{Env, Expr, Ty, infer};

fn call(name: &str, args: Vec<Expr>) -> Expr {
    Expr::Call(name.to_owned(), args)
}
fn path(name: &str) -> Expr {
    Expr::Path(name.to_owned())
}

#[test]
fn weighted_scores() {
    let row = Ty::Record(Env::from([
        ("ok".into(), Ty::Bool),
        ("score".into(), Ty::Int(0, 100)),
    ]));
    let input = Ty::Record(Env::from([
        ("limit".into(), Ty::Int(0, 100)),
        ("rows".into(), Ty::List(Box::new(row), 0, 100)),
    ]));
    let env = Env::from([("in".into(), input)]);
    let test = call(">=", vec![path("x.score"), path("in.limit")]);
    let pred = call("&&", vec![path("x.ok"), test]);
    let selected = call("filter", vec![path("in.rows"), pred]);
    let scores = call("map", vec![selected, path("x.score")]);
    let add = call("+", vec![path("a"), path("x")]);
    let sum = call("fold", vec![scores, Expr::Int(0), add]);
    assert_eq!(infer(&sum, &env), Ok(Ty::Int(0, 10_000)));
}

#[test]
fn count_and_overflow() {
    let answers = Ty::List(Box::new(Ty::Bool), 0, 1_000_000);
    let env = Env::from([("v.answers".into(), answers)]);
    let add = call("+", vec![path("a"), Expr::Int(1)]);
    let body = call("ifelse", vec![path("x"), add, path("a")]);
    let count = |n| call("fold", vec![path("v.answers"), Expr::Int(n), body.clone()]);
    assert_eq!(infer(&count(0), &env), Ok(Ty::Int(0, 1_000_000)));
    assert_eq!(infer(&count(i64::MAX), &env), Err("E_OVERFLOW"));
}

#[test]
fn no_unguarded_math() {
    let env = Env::new();
    let calc = |op, b| infer(&call(op, vec![Expr::Int(i64::MIN), Expr::Int(b)]), &env);
    assert_eq!(calc("/", -1), Err("E_OVERFLOW"));
    assert_eq!(calc("%", -1), Ok(Ty::Int(0, 0)));
    assert_eq!(calc("/", 0), Err("E_DIV_ZERO"));
    assert_eq!(calc("%", 0), Err("E_DIV_ZERO"));
}

#[test]
fn no_lexical_leaks() {
    let expr = call("ifelse", vec![Expr::Bool(false), path("x"), Expr::Int(0)]);
    assert_eq!(infer(&expr, &Env::new()), Err("E_BINDING"));
    let row = Expr::List(vec![Expr::Int(1)]);
    let nested = call("map", vec![row.clone(), path("x")]);
    assert_eq!(
        infer(&call("map", vec![row, nested]), &Env::new()),
        Err("E_SHADOW")
    );
    let text = Expr::Text("é".to_owned());
    assert_eq!(infer(&text, &Env::new()), Ok(Ty::Text(2, 2)));
}

#[test]
fn forbidden_paths() {
    for p in [
        "ctx.task.token",
        "ctx.run.unbound",
        "ctx",
        "c",
        "v",
        "x.score",
        "a",
    ] {
        let env = Env::from([(p.to_owned(), Ty::Bool)]);
        assert_eq!(infer(&path(p), &env), Err("E_BINDING"));
    }
    let env = Env::from([
        ("in.user".into(), Ty::Bool),
        ("in.user.id".into(), Ty::Bool),
    ]);
    assert_eq!(infer(&path("in.user.id"), &env), Err("E_BINDING"));
}
