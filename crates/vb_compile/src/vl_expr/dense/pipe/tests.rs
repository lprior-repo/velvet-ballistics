use super::normalize;

#[test]
fn gleam_pipeline_preserves_argument_order() {
    let input = "in.rows|>filter(x.ok&&x.score>=in.limit)|>map(x.score)|>fold(0,a+x)";
    let out = "fold(in.rows.filter(x,x.ok&&x.score>=in.limit).map(x,x.score),0,a+x)";
    assert_eq!(normalize(input).as_deref(), Ok(out));
    assert_eq!(normalize("in.rows|>size()").as_deref(), Ok("len(in.rows)"));
}

#[test]
fn quantified_stages_bind_x_and_group_receiver() {
    for name in ["all", "exists", "exists_one"] {
        let source = format!("in.b?in.l:in.r|>{name}(x.a||x.b)");
        let target = format!("(in.b?in.l:in.r).{name}(x,x.a||x.b)");
        assert_eq!(normalize(&source), Ok(target));
    }
}

#[test]
fn strings_and_nested_arguments() {
    let input = r#"["a,|>","b"]"#;
    assert_eq!(normalize(input).as_deref(), Ok(input));
    let pipe = r#"["λ|>,\"(","]"]|>map(concat(x,"\\|>)"))|>fold("",concat(x,a))"#;
    let out = r#"fold(map(["λ|>,\"(","]"],concat(x,"\\|>)")),"",concat(x,a))"#;
    assert_eq!(normalize(pipe).as_deref(), Ok(out));
    let keys = "other.any___|>map(x.true)|>fold([1,2],append(a,x))";
    let expanded = "fold(map(other.any___,x.true),[1,2],append(a,x))";
    assert_eq!(normalize(keys).as_deref(), Ok(expanded));
}

#[test]
fn reject_injection_and_broken_framing() {
    for input in [
        "",
        "|>size()",
        "a|>",
        "a|>size()|>",
        "a|size()",
        "a||>size()",
        "a|||>size()",
        "a|>>size()",
    ] {
        assert!(normalize(input).is_err(), "{input:?}");
    }
}

#[test]
fn reject_wrong_stage_or_arity() {
    for input in [
        "a|>size(x)",
        "a|>map()",
        "a|>map(x,y)",
        "a|>filter(x,)",
        "a|>fold(x)",
        "a|>fold(,x)",
        "a|>fold(0,)",
        "a|>fold(0,x,a)",
        "a|>all(x,x)",
        "a|>exists()",
        "a|>limit(1)",
        "a|>fold(0,x).size()",
    ] {
        assert!(normalize(input).is_err(), "{input:?}");
    }
}

#[test]
fn reject_unbalanced_or_nested_pipes() {
    for input in [
        "a,b|>map(x)",
        "([)]",
        "a|>map({x])",
        "a|>map(x|>size())",
        "(a|>map(x))",
        "a|>map(x)\n",
        "a|> map(x)",
        "a|>map(x)||filter(y)",
        "a|>map(x|y)",
        r#""a|>map(x)"#,
        r#"a|>map("bad\q")"#,
        r#"a|>map("bad\")"#,
    ] {
        assert!(normalize(input).is_err(), "{input:?}");
    }
}

#[test]
fn exact_stage_and_byte_limits() {
    assert!(normalize(&format!("x{}", "|>size()".repeat(10))).is_ok());
    assert!(normalize(&format!("x{}", "|>size()".repeat(11))).is_err());
    assert!(normalize(&"x".repeat(4096)).is_ok());
    assert!(normalize(&"x".repeat(4097)).is_err());
    assert!(normalize(&format!("{}|>all(x)", "x".repeat(4086))).is_err());
    assert!(normalize(&format!("{}|>all(x)", "x".repeat(4085))).is_ok());
}
