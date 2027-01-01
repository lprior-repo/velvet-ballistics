use super::{Check, Expr, parse};

fn same(a: &str, b: &str) -> Check<()> {
    assert_eq!(parse(a)?, parse(b)?);
    Ok(())
}

#[test]
fn precedence() -> Check<()> {
    same("!true||false&&2<1+3*4", "(!true)||(false&&(2<(1+(3*4))))")?;
    same("10/5%3-2-1", "(((10/5)%3)-2)-1")?;
    same("in.b?1:in.c?2:3", "ifelse(in.b,1,ifelse(in.c,2,3))")?;
    same("in.b?in.c?1:2:3", "ifelse(in.b,ifelse(in.c,1,2),3)")?;
    same("1<=2&&2<=3", "(1<=2)&&(2<=3)")?;
    same("-in.jobs.size()", "-(len(in.jobs))")
}

#[test]
fn macros() -> Check<()> {
    same(
        "in.rows.filter(x,x>0).map(x,x+2).size()",
        "len(map(filter(in.rows,x>0),x+2))",
    )?;
    same("fold([1,2],0,x-a)", "fold([1,2],0,(x-a))")?;
    for name in ["all", "exists", "exists_one"] {
        let exp = parse(&format!("[true].{name}(x,x)"))?;
        let args = vec![
            Expr::List(vec![Expr::Bool(true)]),
            Expr::Path("x".to_owned()),
        ];
        assert_eq!(exp, Expr::Call(name.to_owned(), args));
        assert!(parse(&format!("{name}([true],x)")).is_err());
    }
    Ok(())
}

#[test]
fn bad_syntax() {
    for source in BAD {
        assert!(parse(source).is_err(), "{source:?}");
    }
}

const BAD: &[&str] = &[
    "",
    "1 ",
    "1\n",
    "[1,]",
    "[1,2",
    "len()",
    "len(1,2)",
    "()",
    "(1)1",
    "(1,2)",
    "a?b",
    "1<2<3",
    "1==2!=3",
    "1>2+3<4",
    "1?2:3:4",
    "1?:2",
    "in.bad__",
    "in.1",
    "in.true",
    "01",
    "9223372036854775808",
    "-(9223372036854775808)",
    "-9223372036854775809",
    "1.2",
    "foo()",
    "x()",
    "foo",
    "null",
    "unit",
    "{}",
    "[1].map(y,y)",
    "in.rows.size(x)",
    "[1].filter(x,)",
    "in.map(x,x,2)",
    "in.a.bad(x,x)",
    "in.x.size().field",
    "\"\\u1234\"",
    "\"\\v\"",
    "\"\n\"",
    "\"unterminated",
    "λ",
    "in.rows .size()",
];

#[test]
fn literals() -> Check<()> {
    assert_eq!(parse("-9223372036854775808")?, Expr::Int(i64::MIN));
    assert_eq!(parse("9223372036854775807")?, Expr::Int(i64::MAX));
    assert_eq!(
        parse(r#""λ\\\"\n\r\t""#)?,
        Expr::Text("λ\\\"\n\r\t".to_owned())
    );
    Ok(())
}

#[test]
fn syntax_limits() {
    for (n, ok) in [(10, true), (11, false), (4095, false)] {
        assert_eq!(parse(&format!("{}1", "!".repeat(n))).is_ok(), ok);
        assert_eq!(parse(&format!("in{}", ".a".repeat(n))).is_ok(), ok);
        assert_eq!(
            parse(&format!("[{}0{}]", "[".repeat(n - 1), "]".repeat(n - 1))).is_ok(),
            ok
        );
    }
    for (n, ok) in [(32, true), (33, false)] {
        assert_eq!(
            parse(&format!("{}1{}", "(".repeat(n), ")".repeat(n))).is_ok(),
            ok
        );
    }
    for (n, ok) in [(2047, true), (2048, false)] {
        assert_eq!(parse(&format!("[{}1]", "1,".repeat(n - 1))).is_ok(), ok);
    }
}
