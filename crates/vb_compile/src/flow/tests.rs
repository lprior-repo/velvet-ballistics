use super::builder::Builder;
use super::error::{Check, FlowError};
use super::expr::{self, Scope, Value};
use super::{FlowPlan, FlowValue, INPUT, checked, compile_flow, plan_parts};
use proptest::prelude::*;
use std::collections::BTreeMap;
use vb_core::errors::EngineError;
use vb_core::ids::{RunId, WorkflowDigest};
use vb_core::root_bundle::OwnedRootBundle;
use vb_core::value_store::ValueStore;
use vb_core::{EngineSignal, StepBudget, new_run_frame, run_until_blocked};
use velvet_compiler::{Expr, Ty};

type Outcome = Result<String, EngineError>;

/// A plan for one expression. It skips the checker, which refuses a program that
/// could fault, so that these tests can see which operands are evaluated.
fn unchecked(raw: &str, input: &Ty, output: &Ty) -> Check<FlowPlan> {
    let expr = Expr::parse(raw).map_err(FlowError::Refused)?;
    let mut plan = Builder::default();
    let value = Value::load(plan.slot()?, input.clone());
    let scope = Scope {
        input: &value,
        constants: &BTreeMap::new(),
        slots: &BTreeMap::new(),
    };
    let value = expr::value(&mut plan, &scope, &expr)?;
    let (result, _) = expr::hold(&mut plan, value)?;
    plan.finish(result);
    let tables = plan.tables()?;
    let builds = tables.builds;
    let digest = WorkflowDigest::from_bytes([1; 32]);
    Ok(FlowPlan {
        workflow: checked(plan_parts("unchecked", input, tables, digest)?)?,
        input: input.clone(),
        output: output.clone(),
        deadline: core::num::NonZeroU64::MIN,
        builds,
    })
}

fn drive(plan: &FlowPlan, bundle: &OwnedRootBundle) -> Check<Outcome> {
    let broken = |what: String| FlowError::Plan(what);
    let workflow = plan.workflow();
    let mut store = ValueStore::from_checkpoint_v1(bundle.checkpoint().clone())
        .map_err(|e| broken(e.to_string()))?;
    let mut frame = new_run_frame(RunId::new(1), workflow).map_err(|e| broken(format!("{e:?}")))?;
    let (input, _) = bundle.root(INPUT).ok_or(broken("no input".into()))?;
    frame
        .write_slot(INPUT, input)
        .map_err(|e| broken(e.to_string()))?;
    let signal = run_until_blocked(workflow, &mut frame, StepBudget::new(10_000), &mut store);
    match signal {
        Ok(EngineSignal::Finished(value, _)) => Ok(Ok(plan.result(value, &store)?.to_string())),
        Ok(other) => Err(broken(format!("{other:?}"))),
        Err(error) => Ok(Err(error)),
    }
}

fn eval(raw: &str, input: &Ty, output: &Ty, json: &str) -> Check<Outcome> {
    let plan = unchecked(raw, input, output)?;
    drive(&plan, &plan.input(json)?)
}

const ANY: Ty = Ty::Int(i64::MIN, i64::MAX);

fn record(fields: &[(&str, Ty)]) -> Ty {
    let fields = fields.iter().map(|(name, ty)| ((*name).into(), ty.clone()));
    Ty::Record(fields.collect())
}

fn pair() -> Ty {
    record(&[("a", ANY), ("b", ANY)])
}

fn ints(raw: &str, a: i64, b: i64) -> Check<Outcome> {
    eval(raw, &pair(), &ANY, &format!("{{\"a\":{a},\"b\":{b}}}"))
}

fn truth(raw: &str, a: i64, b: i64) -> Check<Outcome> {
    eval(raw, &pair(), &Ty::Bool, &format!("{{\"a\":{a},\"b\":{b}}}"))
}

fn value(text: &str) -> Check<Outcome> {
    Ok(Ok(text.into()))
}

#[test]
fn division_leaves_a_remainder_that_is_never_negative() {
    assert_eq!(ints("in.a/in.b", -7, 3), value("-3"));
    assert_eq!(ints("in.a%in.b", -7, 3), value("2"));
    assert_eq!(ints("in.a/in.b", -7, -3), value("3"));
    assert_eq!(ints("-in.a", 7, 0), value("-7"));
    assert_eq!(
        ints("in.a%in.b", i64::MIN, -1),
        value("0"),
        "the quotient overflows, the remainder does not"
    );
}

#[test]
fn an_operand_that_is_not_needed_is_never_evaluated() {
    let zero = Ok(Err(EngineError::DivisionByZero));
    assert_eq!(truth("in.a/in.b>1", 8, 0), zero);
    assert_eq!(truth("in.b!=0&&in.a/in.b>1", 8, 0), value("false"));
    assert_eq!(truth("in.b!=0&&in.a/in.b>1", 8, 2), value("true"));
    assert_eq!(truth("in.b==0||in.a/in.b>1", 8, 0), value("true"));
    assert_eq!(truth("in.b==0||in.a/in.b>1", 8, 5), value("false"));
    assert_eq!(ints("in.b==0?-1:in.a/in.b", 8, 0), value("-1"));
    assert_eq!(ints("in.b==0?-1:in.a/in.b", 8, 2), value("4"));
    assert_eq!(ints("ifelse(in.b==0,in.a/in.b,1)", 8, 0), zero);
    assert_eq!(truth("in.a/in.b>1||true", 8, 0), zero);
    let nested = "!(in.b!=0&&(in.a/in.b>1||in.a%in.b==1))?in.b:in.a/in.b";
    assert_eq!(ints(nested, 8, 0), value("0"));
    assert_eq!(ints(nested, 8, 3), value("2"));
}

#[test]
fn records_are_built_read_and_passed_on() {
    let ty = record(&[("n", ANY), ("who", Ty::Text(0, 9))]);
    let nested = record(&[("a", ty.clone()), ("ok", Ty::Bool)]);
    let json = r#"{"a":{"n":4,"who":"x\"\\"},"ok":true}"#;
    let pass = eval("in", &nested, &nested, json);
    assert_eq!(pass, value(json));
    let built = eval("{n=in.a.n*2,who=in.ok?in.a.who:\"no\"}", &nested, &ty, json);
    assert_eq!(built, value(r#"{"n":8,"who":"x\"\\"}"#));
    let empty = eval("{}", &ty, &record(&[]), r#"{"n":1,"who":""}"#);
    assert_eq!(empty, value("{}"));
}

#[test]
fn equal_texts_are_equal_wherever_they_came_from() {
    let ty = record(&[("x", Ty::Text(0, 9)), ("y", Ty::Text(0, 9))]);
    let run = |raw: &str, json: &str| eval(raw, &ty, &Ty::Bool, json);
    assert_eq!(run("in.x==in.y", r#"{"x":"new","y":"new"}"#), value("true"));
    assert_eq!(
        run("in.x==\"ship\"", r#"{"x":"ship","y":""}"#),
        value("true")
    );
    assert_eq!(
        run("in.x!=\"ship\"", r#"{"x":"hold","y":""}"#),
        value("true")
    );
}

#[test]
fn lists_pass_through_and_have_a_length() {
    let list = Ty::List(0, 3, Box::new(ANY));
    assert_eq!(eval("in", &list, &list, "[3,1,2]"), value("[3,1,2]"));
    assert_eq!(eval("len(in)+1", &list, &ANY, "[3,1]"), value("3"));
    assert_eq!(eval("[len(in),2]", &list, &list, "[]"), value("[0,2]"));
}

#[test]
fn constructs_without_a_runtime_meaning_are_named() {
    let list = Ty::List(0, 3, Box::new(ANY));
    for (raw, ty, what) in [
        ("concat(\"a\",\"b\")", &ANY, "intrinsic `concat`"),
        ("in.map(x,x)", &list, "intrinsic `map`"),
        ("in==in", &list, "operator `==` on list"),
        ("\"a\"<\"b\"", &ANY, "operator `<` on text"),
        ("false<true", &ANY, "operator `<` on bool"),
        ("ctx.run.id", &ANY, "name `ctx.run.id`"),
    ] {
        let site = String::new();
        let what = what.to_owned();
        let refused = unchecked(raw, ty, ty).map(|_| ());
        assert_eq!(refused, Err(FlowError::Unsupported { site, what }), "{raw}");
    }
}

#[test]
fn an_input_outside_its_type_is_named() {
    let ty = record(&[
        ("flag", Ty::Exact(true)),
        ("list", Ty::List(1, 2, Box::new(Ty::Int(0, 9)))),
        ("tag", Ty::Labels(vec!["hold".into(), "ship".into()])),
    ]);
    let good = r#"{"flag":true,"list":[1],"tag":"ship"}"#;
    let plan = unchecked("in.list", &ty, &Ty::List(0, 2, Box::new(ANY)));
    let refused = |json: &str| match plan.as_ref().map(|plan| plan.input(json).map(|_| ())) {
        Ok(Err(FlowError::Input { path, .. })) => path,
        other => format!("{other:?}"),
    };
    assert_eq!(refused(good), "Ok(Ok(()))");
    assert_eq!(refused(&good.replace("true", "false")), "in.flag");
    assert_eq!(refused(&good.replace("[1]", "[1,10]")), "in.list[1]");
    assert_eq!(refused(&good.replace("[1]", "[]")), "in.list");
    assert_eq!(refused(&good.replace("ship", "fly")), "in.tag");
    assert_eq!(refused(&good.replace("\"tag\"", "\"tap\"")), "in");
    assert_eq!(refused(&good.replace("[1]", "[1.5]")), "in");
    assert_eq!(refused("{\"flag\":true,\"flag\":true}"), "in");
}

/// The meaning of B5 for the generated subset, written as plainly as possible.
/// Numbers and truths share one type: a truth is 0 or 1.
fn meaning(expr: &Expr, a: i64, b: i64) -> Option<i64> {
    let run = |expr: &Expr| meaning(expr, a, b);
    match expr {
        Expr::Int(number) => Some(*number),
        Expr::Bool(truth) => Some(i64::from(*truth)),
        Expr::Path(path) => Some(if path == "in.a" { a } else { b }),
        Expr::Call(name, args) => match (name.as_str(), args.as_slice()) {
            ("neg", [x]) => run(x)?.checked_neg(),
            ("!", [x]) => Some(i64::from(run(x)? == 0)),
            ("&&", [x, y]) => {
                if run(x)? == 0 {
                    Some(0)
                } else {
                    run(y)
                }
            }
            ("||", [x, y]) => {
                if run(x)? == 1 {
                    Some(1)
                } else {
                    run(y)
                }
            }
            ("ifelse", [p, x, y]) => {
                if run(p)? == 1 {
                    run(x)
                } else {
                    run(y)
                }
            }
            (op, [x, y]) => {
                let (x, y) = (run(x)?, run(y)?);
                match op {
                    "+" => x.checked_add(y),
                    "-" => x.checked_sub(y),
                    "*" => x.checked_mul(y),
                    "/" => x.checked_div_euclid(y),
                    "%" if y == -1 => Some(0),
                    "%" => x.checked_rem_euclid(y),
                    "==" => Some(i64::from(x == y)),
                    "<" => Some(i64::from(x < y)),
                    ">=" => Some(i64::from(x >= y)),
                    _ => None,
                }
            }
            _ => None,
        },
        _ => None,
    }
}

fn number(depth: u32) -> BoxedStrategy<String> {
    let leaf = prop_oneof![
        Just("in.a".to_owned()),
        Just("in.b".to_owned()),
        (0_i64..9).prop_map(|n| n.to_string()),
    ];
    if depth == 0 {
        return leaf.boxed();
    }
    let inner = || number(depth.saturating_sub(1));
    let op = prop::sample::select(vec!["+", "-", "*", "/", "%"]);
    prop_oneof![
        1 => leaf,
        4 => (inner(), op, inner()).prop_map(|(x, op, y)| format!("({x}{op}{y})")),
        1 => inner().prop_map(|x| format!("(-{x})")),
        2 => (truths(depth.saturating_sub(1)), inner(), inner())
            .prop_map(|(p, x, y)| format!("({p}?{x}:{y})")),
    ]
    .boxed()
}

fn truths(depth: u32) -> BoxedStrategy<String> {
    if depth == 0 {
        return prop_oneof![Just("true".to_owned()), Just("false".to_owned())].boxed();
    }
    let inner = || truths(depth.saturating_sub(1));
    let numbers = || number(depth.saturating_sub(1));
    let op = prop::sample::select(vec!["==", "<", ">="]);
    prop_oneof![
        3 => (numbers(), op, numbers()).prop_map(|(x, op, y)| format!("({x}{op}{y})")),
        2 => (inner(), inner()).prop_map(|(x, y)| format!("({x}&&{y})")),
        2 => (inner(), inner()).prop_map(|(x, y)| format!("({x}||{y})")),
        1 => inner().prop_map(|x| format!("(!{x})")),
    ]
    .boxed()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(600))]

    /// The plan gives the value of the language, and faults exactly when it does.
    #[test]
    fn plans_agree_with_the_language(
        raw in number(3),
        a in prop_oneof![-9_i64..9, any::<i64>()],
        b in -3_i64..4,
    ) {
        let expr = Expr::parse(&raw).map_err(TestCaseError::fail)?;
        let expected = meaning(&expr, a, b).map(|n| n.to_string());
        match ints(&raw, a, b) {
            Ok(outcome) => prop_assert_eq!(outcome.ok(), expected, "{}", raw),
            Err(error) => prop_assert!(false, "{raw}: {error}"),
        }
    }
}

const TRIAGE: &str = include_str!("../../../../examples/flow/triage.vl");
const TRIAGE_HOST: &str = include_str!("../../../../examples/flow/triage.json");

#[test]
fn a_program_without_its_own_contract_has_no_plan() {
    let refused = |source: &str, host: &str| compile_flow(source, host).map(|_| ()).err();
    assert_eq!(refused(TRIAGE, TRIAGE_HOST), None);
    let changed = TRIAGE.replace("floor=80", "floor=81");
    assert_eq!(
        refused(&changed, TRIAGE_HOST),
        Some(FlowError::Refused("E_POLICY"))
    );
    assert_eq!(refused(TRIAGE, "{}"), Some(FlowError::Refused("E_KEY")));
}

#[test]
fn the_plan_digest_covers_the_source_and_the_contract() {
    let digest = |host: &str| {
        let plan = compile_flow(TRIAGE, host);
        plan.map(|plan| plan.workflow().digest())
    };
    let wider = TRIAGE_HOST.replace("\"seconds\": 60", "\"seconds\": 61");
    assert_ne!(wider, TRIAGE_HOST);
    assert!(digest(TRIAGE_HOST).is_ok());
    assert_eq!(digest(TRIAGE_HOST), digest(TRIAGE_HOST));
    assert_ne!(digest(TRIAGE_HOST), digest(&wider));
}

#[test]
fn json_output_escapes_control_characters() {
    let text = FlowValue::Text("a\u{1}\n\"".into());
    assert_eq!(text.to_string(), "\"a\\u0001\\n\\\"\"");
}
