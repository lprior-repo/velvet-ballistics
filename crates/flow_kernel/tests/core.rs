use flow_kernel::{Answer, Refusal, check};

fn script(declarations: &str, assertions: &str) -> Result<String, Refusal> {
    let options = [
        "(set-option :auto_config false)",
        "(set-option :smt.random_seed 0)",
        "(set-option :sat.random_seed 0)",
        "(set-option :parallel.enable false)",
        "(set-option :timeout 4294967295)",
        "(set-option :rlimit 20000000)",
        "(set-logic QF_LIA)",
    ];
    let mut text = options.join("\n");
    for declaration in declarations.split(";").filter(|v| !v.is_empty()) {
        text.push('\n');
        text.push_str("(declare-const ");
        text.push_str(declaration);
        text.push(')');
    }
    for assertion in assertions.split(";").filter(|v| !v.is_empty()) {
        text.push('\n');
        text.push_str("(assert ");
        text.push_str(assertion);
        text.push(')');
    }
    text.push_str("\n(check-sat)");
    Ok(text)
}

#[test]
fn models_and_refusals() -> Result<(), Refusal> {
    let text = script("x Int; p Bool", "(>= x (- 2)); (=> p (< x 0))")?;
    assert_eq!(
        check(&text, Answer::Sat, "(model (x (- 2)) (p false))"),
        Ok(())
    );
    assert_eq!(
        check(&text, Answer::Sat, "(model (p false) (x (- 2)))"),
        Err(Refusal::InvalidCertificate)
    );
    assert_eq!(
        check(&text, Answer::Sat, "(model (x (- 3)) (p false))"),
        Err(Refusal::InvalidCertificate)
    );
    assert_eq!(
        check(&text, Answer::Sat, "(model (x 0) (p true))"),
        Err(Refusal::InvalidCertificate)
    );
    assert_eq!(
        check(&text, Answer::Unsat, "(leaf (a0 1))"),
        Err(Refusal::InvalidCertificate)
    );
    Ok(())
}

#[test]
fn unsat_leaves_and_splits() -> Result<(), Refusal> {
    let text = script("x Int", "(<= x 0);(>= x 1)")?;
    let flat = "(leaf (a0 1) (a1 1))";
    assert_eq!(check(&text, Answer::Unsat, flat), Ok(()));
    assert_eq!(
        check(&text, Answer::Unsat, "(leaf (a0 1))"),
        Err(Refusal::InvalidCertificate)
    );
    assert_eq!(
        check(&text, Answer::Unsat, "(leaf (a0 1) (a1 0))"),
        Err(Refusal::InvalidCertificate)
    );
    assert_eq!(
        check(&text, Answer::Unsat, "(leaf (a0 1) (a1 1) (p0 1))"),
        Err(Refusal::InvalidCertificate)
    );

    let split = "(le x 0 (leaf (p0 1) (a1 1)) (leaf (p0 1) (a0 1)))";
    assert_eq!(check(&text, Answer::Unsat, split), Ok(()));

    let bool_text = script("p Bool", "p;(not p)")?;
    let bool_split = "(bool p (leaf (a1 1)) (leaf (a0 1)))";
    assert_eq!(check(&bool_text, Answer::Unsat, bool_split), Ok(()));
    let wrong = "(bool p (leaf (a0 1)) (leaf (a1 1)))";
    assert_eq!(
        check(&bool_text, Answer::Unsat, wrong),
        Err(Refusal::InvalidCertificate)
    );
    Ok(())
}

#[test]
fn strict_script_reader() -> Result<(), Refusal> {
    let valid = script("x Int", "(<= x (+ 1 2));(= x 3)")?;
    assert_eq!(check(&valid, Answer::Sat, "(model (x 3))"), Ok(()));
    let mutations = [
        valid.replace("QF_LIA", "QF_NIA"),
        valid.replacen("(set-option :rlimit 20000000)", "(set-option :rlimit 1)", 1),
        valid.replacen(
            "(declare-const x Int)",
            "(declare-const x Int)(declare-const x Bool)",
            1,
        ),
        valid.replace("(<= x", "(< y"),
        valid.replace("(check-sat)", "(check-sat)(check-sat)"),
        valid.replace("(declare-const x Int)", "(declare-const x Real)"),
    ];
    for mutated in mutations {
        assert!(check(&mutated, Answer::Sat, "(model (x 3))").is_err());
    }
    assert_eq!(
        check(&valid, Answer::Sat, "(model (x 3) (x 3))"),
        Err(Refusal::InvalidCertificate)
    );
    Ok(())
}
