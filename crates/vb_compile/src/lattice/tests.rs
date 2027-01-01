use super::*;
use Value::{Bool, Int, Text};

#[test]
fn monotonicity_and_bottom() -> Result<(), &'static str> {
    let a = parse_constraint("int&>0&<=60")?;
    assert_eq!(a.bounds(), Some((1, 60)));
    let b = parse_constraint("int&>=5&<=15")?;
    if a.narrow(&b)? != b || b.narrow(&a) != Err("E_WIDEN") {
        return Err("widened");
    }
    let cases = [
        a,
        b,
        Constraint::TOP,
        Constraint::BOTTOM,
        Constraint::BOOL,
        parse_constraint("str&len>0&len<=5")?,
        parse_constraint("\"large\"|\"small\"")?,
    ];
    laws(&cases)
}
fn laws(cases: &[Constraint]) -> Result<(), &'static str> {
    for x in cases {
        for y in cases {
            if x.meet(y) != y.meet(x) || &x.meet(x) != x {
                return Err("meet law");
            }
            for z in cases {
                if x.meet(y).meet(z) != x.meet(&y.meet(z)) {
                    return Err("associativity");
                }
            }
        }
    }
    Ok(())
}

#[test]
fn bounds_labels_and_syntax() -> Result<(), &'static str> {
    let labels = parse_constraint("\"size/L\"|\"size/M\"|\"size/S\"|\"status/draft\"")?;
    let short = labels.meet(&parse_constraint("str&len==6")?);
    if !short.admits(Text("size/L"))
        || short.admits(Text("status/draft"))
        || labels.admits(Text("other"))
        || labels.admits(Int(0))
    {
        return Err("labels");
    }
    Ok(())
}
#[test]
fn invalid_constraints() -> Result<(), &'static str> {
    for s in [
        "int&>9223372036854775807",
        "int&<-9223372036854775808",
        "int&>4&<5",
        "int&>01",
        "bool&true",
        "str&len<0",
        "\"b\"|\"a\"",
        "\"x\"|\"x\"",
        "int|str",
    ] {
        if parse_constraint(s).is_ok() {
            return Err("invalid constraint");
        }
    }
    if parse_constraint("int&<=60&>0")? != parse_constraint("int&>0&<=60")? {
        return Err("order");
    }
    Ok(())
}

fn request() -> Vec<(&'static str, Value<'static>)> {
    vec![
        ("m", Text("POST")),
        ("scheme", Text("https")),
        ("to_s", Int(15)),
        ("retry", Bool(true)),
        ("rate", Bool(false)),
        ("mutates", Bool(true)),
        ("dedup", Bool(true)),
        ("idem", Text("logical")),
    ]
}

#[test]
fn immutable_http_rules() -> Result<(), &'static str> {
    check_http(&request(), &["Accept"]).map_err(|e| e.code)?;
    for (k, v) in [
        ("to_s", Int(120)),
        ("scheme", Text("http")),
        ("hb_s", Int(15)),
        ("dedup", Bool(false)),
        ("idem", Text("none")),
        ("idem", Text("unsafe_ack")),
        ("timout_s", Int(1)),
        ("m", Text("EXEC")),
    ] {
        let mut facts = request();
        facts.retain(|(key, _)| *key != k);
        facts.push((k, v));
        if check_http(&facts, &[])
            .err()
            .is_none_or(|e| e.field != k && e.field != "idem")
        {
            return Err("wrong diagnostic");
        }
    }
    Ok(())
}
#[test]
fn forbidden_headers() -> Result<(), &'static str> {
    for key in [
        "Authorization",
        "uSeR-AGENT",
        "x-FORWARDED-for",
        " Sec-Fetch-X",
        "SEC-ch-UA-Test",
    ] {
        if check_http(&request(), &[key]).is_ok() {
            return Err("header");
        }
    }
    if check_http(&request(), &["Foo", "foo"]).is_ok() {
        return Err("duplicate");
    }
    Ok(())
}

#[test]
fn child_map_isolation() -> Result<(), &'static str> {
    let mut m = vec![
        ("label", Text("jobs")),
        ("max_items", Int(2)),
        ("conc", Int(2)),
        ("tol_cnt", Int(0)),
        ("tol_pct", Int(0)),
        ("uses", Int(0)),
    ];
    check_child_map(&m).map_err(|e| e.code)?;
    m.pop().ok_or("empty")?;
    if check_child_map(&m).is_ok() {
        return Err("missing");
    }
    m.push(("uses", Int(1)));
    if check_child_map(&m).is_ok() {
        return Err("capture");
    }
    Ok(())
}

#[test]
fn required_optional_and_duplicates() -> Result<(), &'static str> {
    let fields = closed_fields()?;
    check_record(&fields, &[("pr", Int(1))]).map_err(|e| e.code)?;
    for (facts, expected) in [
        (vec![], "E_REQUIRED"),
        (vec![("pr", Int(1)), ("pr", Int(1))], "E_DUPLICATE"),
        (vec![("pr", Int(1)), ("label", Text("other"))], "E_BOTTOM"),
        (
            vec![("pr", Int(1)), ("extra", Text("ignored"))],
            "E_UNKNOWN",
        ),
    ] {
        if check_record(&fields, &facts)
            .err()
            .is_none_or(|e| e.code != expected)
        {
            return Err("bad refusal");
        }
    }
    Ok(())
}

#[test]
fn rate_wait_is_a_repeat() -> Result<(), &'static str> {
    let mut facts = request();
    facts.retain(|(key, _)| !matches!(*key, "retry" | "rate" | "idem" | "mutates"));
    facts.extend([
        ("mutates", Bool(false)),
        ("retry", Bool(false)),
        ("rate", Bool(true)),
        ("idem", Text("none")),
    ]);
    if check_http(&facts, &[])
        .err()
        .is_none_or(|e| e.code != "E_IDEM")
    {
        return Err("rate repeat");
    }
    Ok(())
}

#[test]
fn budgets_are_rejections_not_truncation() -> Result<(), &'static str> {
    let terms = format!("int{}", "&>=0".repeat(17));
    let long = "a".repeat(4097);
    for text in [terms, long] {
        if parse_constraint(&text) != Err("E_BUDGET") {
            return Err("budget");
        }
    }
    if Constraint::labels(&["a"; 65]) != Err("E_BUDGET") {
        return Err("labels");
    }
    if !parse_constraint("str&len==2")?.admits(Text("é")) {
        return Err("utf8");
    }
    Ok(())
}

fn closed_fields() -> Result<[Field<'static>; 2], &'static str> {
    let fields = [
        Field {
            name: "pr",
            domain: parse_constraint("int&>0&<=10000000")?,
            required: true,
        },
        Field {
            name: "label",
            domain: parse_constraint("\"large\"|\"small\"")?,
            required: false,
        },
    ];
    Ok(fields)
}

#[test]
fn http_timing_edges() -> Result<(), &'static str> {
    let mut facts = request();
    facts.retain(|(key, _)| *key != "to_s");
    facts.extend([("to_s", Int(60)), ("hb_s", Int(59))]);
    check_http(&facts, &["accept"]).map_err(|e| e.code)?;
    facts.retain(|(key, _)| *key != "to_s");
    facts.push(("to_s", Int(61)));
    if check_http(&facts, &[])
        .err()
        .is_none_or(|e| e.field != "to_s")
    {
        return Err("timeout");
    }
    Ok(())
}

#[test]
fn child_width_must_fit_input() {
    let facts = [
        ("label", Text("jobs")),
        ("max_items", Int(3)),
        ("conc", Int(4)),
        ("tol_cnt", Int(0)),
        ("tol_pct", Int(0)),
        ("uses", Int(0)),
    ];
    assert!(check_child_map(&facts).is_err());
}
