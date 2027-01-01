//! The spelled-out form is the authored form. It must mean what its one-line form means.
use super::*;

macro_rules! contract {
    ($name:literal) => {
        include_str!(concat!("../../tests/fixtures/contracts/", $name, ".json"))
    };
}

/// Every Dense Flow example. Together they use all twelve node kinds.
const CONTRACTS: [&str; 11] = [
    contract!("census"),
    contract!("children"),
    contract!("divide"),
    contract!("fork"),
    contract!("invert"),
    contract!("label"),
    contract!("observe"),
    contract!("predicate"),
    contract!("review-flow"),
    contract!("score"),
    contract!("single"),
];

fn spelled(raw: &str) -> R<(Json, String, String)> {
    let host = Json::parse(raw)?;
    let dense = host.key("approved")?.text()?.to_owned();
    let full = expand(&dense)?;
    let Json::Object(mut fields, bytes) = host else {
        return Err("E_OBJECT");
    };
    fields.insert("approved".into(), Json::Text(full.clone()));
    Ok((Json::Object(fields, bytes), dense, full))
}

fn cost(source: &str, host: &Json) -> R<(Ty, Ty, Cost)> {
    compile(source, host, &mut Proof::new(20_000_000)?)
}

fn same_program(raw: &str) -> R<bool> {
    let (host, dense, full) = spelled(raw)?;
    let folded = crate::structural::dense(&full)?;
    Ok(expand(&folded)? == full && cost(&full, &host)? == cost(&dense, &Json::parse(raw)?)?)
}

#[test]
fn every_example_checks_alike_in_both_forms() {
    for raw in CONTRACTS {
        assert_eq!(same_program(raw), Ok(true), "{raw}");
    }
}

#[test]
fn a_spelled_out_file_needs_its_own_approval() {
    for raw in CONTRACTS {
        let outcome = spelled(raw).and_then(|(_, _, full)| cost(&full, &Json::parse(raw)?));
        assert_eq!(outcome, Err("E_POLICY"));
    }
}

#[test]
fn faults_are_found_in_the_spelled_out_form() {
    let changes = [
        ("<=0)", "<0)", "E_DIV_ZERO"),
        (
            "else set=[] next=calculate",
            "else set=[] next=guard",
            "E_ORPHAN",
        ),
        ("uses=[in.divisor]", "uses=[in.divisor,in.value]", "E_USES"),
        ("out=in.value", "out=in.value*9", "E_POST"),
    ];
    for (before, after, expected) in changes {
        let outcome = spelled(contract!("divide")).and_then(|(host, _, full)| {
            let changed = full.replacen(before, after, 1);
            need(changed != full, "E_TEST")?;
            let Json::Object(mut fields, bytes) = host else {
                return Err("E_OBJECT");
            };
            fields.insert("approved".into(), Json::Text(changed.clone()));
            cost(&changed, &Json::Object(fields, bytes))
        });
        assert_eq!(outcome, Err(expected), "{before}");
    }
}

#[test]
fn absolute_waits_and_quoted_syntax_survive_folding() {
    let dense = concat!(
        "flow pause(9s,512,main)\n",
        "const note=\"a, b -> {c} ok err(\"\n",
        "fn main(in:at)->text@hold\n",
        "hold[in:(int&>0)]: until(in) -> both\n",
        "both: pass let a=\"=>let x\",b=c.note -> end\n",
        "end: return v.a==v.b?v.a:\" ok \"\n",
    );
    let full = expand(dense).unwrap_or_default();
    let folded = one_line(&full).map(|text| expand(&text));
    assert!(full.starts_with("wf v=1 name=pause "));
    assert_eq!(folded, Ok(Ok(full.clone())));
}
