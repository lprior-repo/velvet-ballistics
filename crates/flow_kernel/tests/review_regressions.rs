use flow_kernel::{Answer, Answer::Unsat, Refusal, check};

fn script(declarations: &str, assertions: &[&str]) -> String {
    let mut text = "(set-option :auto_config false)\n(set-option :smt.random_seed 0)\n(set-option :sat.random_seed 0)\n(set-option :parallel.enable false)\n(set-option :timeout 4294967295)\n(set-option :rlimit 20000000)\n(set-logic QF_LIA)\n".to_string();
    for declaration in declarations.split(';').filter(|v| !v.is_empty()) {
        text.push_str("(declare-const ");
        text.push_str(declaration);
        text.push_str(")\n");
    }
    for assertion in assertions {
        text.push_str("(assert ");
        text.push_str(assertion);
        text.push_str(")\n");
    }
    text.push_str("(check-sat)");
    text
}

#[test]
fn path_references_and_conjunctions() -> Result<(), Refusal> {
    let direct = script("x Int", &["(<= x 3)", "(>= x 5)"]);
    assert_eq!(check(&direct, Unsat, "(leaf (a0 1) (a1 1))"), Ok(()));

    let gap = script("x Int", &["(<= (* 2 x) 1)", "(>= (* 2 x) 1)"]);
    assert_eq!(
        check(
            &gap,
            Unsat,
            "(le x 0 (leaf (p0 2) (a1 1)) (leaf (p0 2) (a0 1)))"
        ),
        Ok(())
    );

    let two_variables = script("x Int; y Int", &["(>= (+ x y) 9)", "(<= y 1)", "(<= x 7)"]);
    assert_eq!(
        check(
            &two_variables,
            Unsat,
            "(le x 5 (leaf (p0 1) (a0 1) (a1 1)) (leaf (a2 1) (a0 1) (a1 1)))"
        ),
        Ok(())
    );

    let equality = script("x Int", &["(= x 3)", "(>= x 5)"]);
    assert_eq!(check(&equality, Unsat, "(leaf (a0.0 1) (a1 1))"), Ok(()));

    let nested = script("x Int", &["(and (= x 3) (>= x 5))"]);
    assert_eq!(check(&nested, Unsat, "(leaf (a0.0 1) (a0.2 1))"), Ok(()));

    let boolean = script("p Bool", &["p", "(not p)"]);
    assert_eq!(
        check(&boolean, Unsat, "(bool p (leaf (a1 1)) (leaf (a0 1)))"),
        Ok(())
    );
    assert_eq!(
        check(&boolean, Unsat, "(bool p (leaf (a0 1)) (leaf (a1 1)))"),
        Err(Refusal::InvalidCertificate)
    );
    assert_eq!(
        check(&boolean, Unsat, "(leaf (a0.0 1) (a0.1 1))"),
        Err(Refusal::InvalidCertificate)
    );

    let simplified = script("p Bool", &["(or false (and p p))", "(not p)"]);
    assert_eq!(
        check(
            &simplified,
            Unsat,
            "(bool p (leaf (a1 1) (a0 0)) (leaf (a0 1)))"
        ),
        Ok(())
    );

    let constant = script("x Int", &["(or (<= 5 3) (<= x 2))", "(>= x 3)"]);
    assert_eq!(check(&constant, Unsat, "(leaf (a0 1) (a1 1))"), Ok(()));
    Ok(())
}

#[test]
fn rejects_bad_paths_models_and_reserved_names() -> Result<(), Refusal> {
    let text = script("x Int", &["(<= x 3)", "(>= x 5)"]);
    assert_eq!(
        check(&text, Answer::Sat, "(model (x 0))"),
        Err(Refusal::InvalidCertificate)
    );
    assert_eq!(
        check(&text, Unsat, "(leaf)"),
        Err(Refusal::InvalidCertificate)
    );
    assert_eq!(
        check(&text, Unsat, "(le x 0 (leaf (a0 1)))"),
        Err(Refusal::Syntax)
    );
    assert_eq!(
        check(&text, Unsat, "(le x 3 (leaf (p1 1)) (leaf (p0 1) (a0 1)))"),
        Err(Refusal::InvalidCertificate)
    );

    let reserved = script("true Bool", &["true"]);
    assert_eq!(
        check(&reserved, Unsat, "(leaf (a0 1))"),
        Err(Refusal::Syntax)
    );
    Ok(())
}

#[test]
fn certificate_depth_and_shared_budget() -> Result<(), Refusal> {
    let text = script("x Int", &["(<= x 3)", "(>= x 5)"]);
    let leaf = "(leaf (a0 1) (a1 1))";
    let mut deep = leaf.to_string();
    for depth in 0..4_096 {
        let bound = if depth == 200 { 200 } else { 0 };
        deep = format!("(le x {bound} {deep} {leaf})");
    }
    assert_eq!(check(&text, Unsat, &deep), Ok(()));

    let mut excessive = leaf.to_string();
    for _ in 0..4_097 {
        excessive = format!("(le x 0 {excessive} {leaf})");
    }
    assert_eq!(check(&text, Unsat, &excessive), Err(Refusal::TooLarge));

    let repeated = "(le x 0 ".repeat(9_000) + &"(leaf (a0 1) (a1 1)) ".repeat(9_001);
    assert_eq!(check(&text, Unsat, &repeated), Err(Refusal::TooLarge));
    Ok(())
}
