use super::{Check, Env, Proof, Ty, expand, infer, ops, reads, refine};
macro_rules! same {
    ($a:expr,$b:expr) => {
        crate::need(
            $a == $b,
            concat!("expected ", stringify!($b), " at ", line!()),
        )?
    };
}
macro_rules! verify {
    ($a:expr $(,$msg:expr)?) => {
        crate::need($a, concat!("check failed at ", line!()))?
    };
}

fn check(raw: &str, env: &Env) -> Check<Ty> {
    infer(raw, env, 268_435_456, &mut Proof::new(10_000_000)?)
}

fn batch() -> Env {
    let row = Ty::Record(Env::from([
        ("ok".into(), Ty::Bool),
        ("score".into(), Ty::Int(0, 100)),
    ]));
    let fields = Env::from([
        ("rows".into(), Ty::List(0, 100, Box::new(row))),
        ("limit".into(), Ty::Int(0, 100)),
    ]);
    Env::from([("in".into(), Ty::Record(fields))])
}

#[test]
fn score() -> Check<()> {
    let src = "in.rows|>filter(x.ok&&x.score>=in.limit)|>map(x.score)|>fold(0,a+x)";
    let mut proof = Proof::new(1_000_000)?;
    let result = infer(src, &batch(), 65536, &mut proof)?;
    same!(result, Ty::Int(0, 10_000));
    same!(proof.count(), 9);
    same!(check(&expand(src)?, &batch())?, result);
    same!(
        expand(src)?,
        "fold(in.rows.filter(x,x.ok&&x.score>=in.limit).map(x,x.score),0,a+x)"
    );
    same!(
        reads(src)?.into_iter().collect::<Vec<_>>(),
        ["in.limit", "in.rows"]
    );
    Ok(())
}

#[test]
fn unary_guards() -> Check<()> {
    let env = Env::from([("in".into(), Ty::Int(-10, 10))]);
    let branch = refine("!(in<=0)", &env, true)?;
    same!(check("10/in", &branch)?, Ty::Int(1, 10));
    verify!(check("10/in", &refine("in<0", &env, false)?).is_err());
    same!(check("-in", &branch)?, Ty::Int(-10, -1));
    verify!(check("--9223372036854775808", &env).is_err());
    same!(check("-9223372036854775808%-1", &env)?, Ty::Int(0, 0));
    Ok(())
}

#[test]
fn lookup() -> Check<()> {
    let env = Env::from([(
        "in".into(),
        Ty::Record(Env::from([
            ("i".into(), Ty::Int(0, 7)),
            ("rows".into(), Ty::List(8, 8, Box::new(Ty::Bool))),
        ])),
    )]);
    let ty = check(
        "{approved=or_default(get(in.rows,in.i),false),i=in.i+1,rows=in.rows}",
        &env,
    )?;
    same!(ty.field("approved")?, &Ty::Bool);
    same!(ty.field("i")?, &Ty::Int(1, 8));
    Ok(())
}

#[test]
fn million() -> Check<()> {
    let answers = Ty::List(0, 1_000_000, Box::new(Ty::Bool));
    let env = Env::from([("in".into(), answers)]);
    for body in ["ifelse(x,a+1,a)", "x?a+1:a"] {
        same!(
            check(&format!("fold(in,0,{body})"), &env)?,
            Ty::Int(0, 1_000_000)
        );
    }
    Ok(())
}

#[test]
fn order() -> Check<()> {
    same!(check("fold([1,2],0,x-a)", &Env::new())?, Ty::Int(-1, -1));
    same!(check("fold([1,2,3],0,x-a)", &Env::new())?, Ty::Int(2, 2));
    same!(
        check("false?[1,2]:[3]|>size()", &Env::new())?,
        Ty::Int(1, 2)
    );
    for bad in [
        "fold([1,2],9223372036854775806,a+x)",
        "fold([true,false],0,a+(1/0))",
        "fold([1],0,x>0)",
        "fold([1],0,a+a)",
        "fold([1],0,ifelse(false,1/0,a))",
    ] {
        verify!(check(bad, &Env::new()).is_err(), "{bad}");
    }
    Ok(())
}

#[test]
fn predicates() -> Check<()> {
    for op in ["all", "exists", "exists_one"] {
        same!(
            check(&format!("in.rows.{op}(x,x.ok)?100:0"), &batch())?,
            Ty::Int(0, 100)
        );
    }
    same!(check("in.rows.size()", &batch())?, Ty::Int(0, 100));
    Ok(())
}

#[test]
fn values() -> Check<()> {
    let env = Env::new();
    same!(check("at(tuple(1,true),0)", &env)?, Ty::Int(1, 1));
    same!(
        check("merge({a=1},{a=2,b=3})", &env)?.field("a")?,
        &Ty::Int(2, 2)
    );
    same!(
        check("append([],1)", &env)?,
        Ty::List(1, 1, Box::new(Ty::Int(1, 1)))
    );
    same!(check("match_option(some(3),0,x)", &env)?, Ty::Int(0, 3));
    same!(
        check(r#"match_result(decode64("Ag=="),bytes_len(x),0)"#, &env)?,
        Ty::Int(0, 3)
    );
    verify!(matches!(
        check("true?ok(1):error(false)", &env)?,
        Ty::Result(..)
    ));
    let env = Env::from([(
        "in".into(),
        Ty::Variant(Env::from([("on".into(), Ty::Bool)])),
    )]);
    same!(
        check(r#"payload(in,"on")"#, &env)?,
        Ty::Option(Box::new(Ty::Bool))
    );
    Ok(())
}

#[test]
fn text() -> Check<()> {
    let env = Env::new();
    same!(
        check(r#"true?"ship":"hold""#, &env)?,
        Ty::Labels(vec!["hold".into(), "ship".into()])
    );
    same!(check(r#"glob("abc","a*")"#, &env)?, Ty::Bool);
    same!(check(r#"bytes_len(concat("a","é"))"#, &env)?, Ty::Int(3, 3));
    same!(check(r#"len(split("a,,b",","))"#, &env)?, Ty::Int(1, 5));
    same!(reads(r#""in.secret""#)?.len(), 0);
    Ok(())
}

#[test]
fn rejection() {
    for src in [
        "1+true",
        "in.a",
        "1/0",
        "1%0",
        "1.0/2.0",
        "1.0+1",
        "unknown(1)",
        "{x=1,x=2}",
        "{z=1,a=2}",
        "all([1],true)",
        "[1].filter(x,x)",
        "map([1],map([2],x))",
        "in.foo__",
        "true?1:false",
        "ctx.task.token",
        "x",
        "v",
        "none()",
        "[]",
        "ok(1)",
        "0+001",
        "at(tuple(1),1)",
        "false&&untrusted()",
        r#"glob("a","a\\q")"#,
        "range(0,1,0)",
        "1<2<3",
        "1/(-1+1)",
        "1\n",
        "a()",
        "in.unknown",
        "9223372036854775808",
        "-(9223372036854775808)",
        "-9223372036854775808/-1",
        "9223372036854775807+1",
        "range(0,4294967296,1)",
        "range(0,16777216,1)",
        "-----------1",
    ] {
        assert!(check(src, &batch()).is_err(), "{src}");
    }
}

#[test]
fn cap() -> Check<()> {
    let mut p = Proof::new(1_000_000)?;
    verify!(infer("len(range(0,1000,1))", &Env::new(), 32, &mut p).is_err());
    verify!(infer("or_default(get([true],0),true)", &Env::new(), 1, &mut p).is_err());
    for c in (0_u8..32).chain(127..=159) {
        verify!(check(&format!("\"{}\"", char::from(c)), &Env::new()).is_err());
    }
    Ok(())
}

#[test]
fn arithmetic() -> Check<()> {
    let ranges: Vec<_> = (-3..=3)
        .flat_map(|lo| (lo..=3).map(move |hi| (lo, hi)))
        .collect();
    for (a, b) in &ranges {
        for (c, d) in &ranges {
            let lhs = Ty::Int(*a, *b);
            let rhs = Ty::Int(*c, *d);
            for op in ["+", "-", "*", "/", "%"] {
                let result = ops::math(op, &lhs, &rhs);
                if matches!(op, "/" | "%") && *c <= 0 && *d >= 0 {
                    verify!(result.is_err());
                    continue;
                }
                let (l, h) = result?.range()?;
                for x in *a..=*b {
                    for y in *c..=*d {
                        let z = match op {
                            "+" => x.checked_add(y),
                            "-" => x.checked_sub(y),
                            "*" => x.checked_mul(y),
                            "/" => x.checked_div_euclid(y),
                            "%" => x.checked_rem_euclid(y),
                            _ => None,
                        }
                        .ok_or("E_TEST")?;
                        verify!(l <= z && z <= h);
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn witness_edges() -> Check<()> {
    for x in ["in+1", "1-in", "in*-3", "7*in", "in*0", "in/-1", "in%2"] {
        let mut proof = Proof::new(100_000)?;
        let env = Env::from([("in".into(), Ty::Int(-3, 7))]);
        infer(x, &env, 4096, &mut proof)?;
        verify!(proof.count() > 0);
    }
    Ok(())
}

#[test]
fn path_fragments() -> Check<()> {
    let env = Env::from([("in".into(), Ty::Labels(vec!["/".into(), "a".into()]))]);
    verify!(reads("v")?.contains("v"));
    same!(
        check(r#"concat("//","x")"#, &env)?,
        Ty::Labels(vec!["//x".into()])
    );
    for bad in [
        r#"concat("//","x")"#,
        r#"concat("//",decimal(1))"#,
        r#"concat("/",concat("/",decimal(1)))"#,
        r#"concat("/",in)"#,
        r#"concat("/.",true?".":"x")"#,
        r#"concat(concat("/x/",decimal(1)),"/../y")"#,
        r#"concat("/?",decimal(1))"#,
        r#"concat(decimal(1),"/")"#,
    ] {
        check(bad, &env)?;
        verify!(super::http_path(bad, &env).is_err());
    }
    super::http_path(r#"concat("/pr/",decimal(1))"#, &env)?;
    super::http_path(r#"concat("/.",true?".x":"x")"#, &env)?;
    Ok(())
}
