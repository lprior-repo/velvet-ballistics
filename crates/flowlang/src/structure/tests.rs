use std::collections::BTreeMap;

use crate::ast::*;
use crate::diag::Code;

use super::{Density, claims, graphs};

fn name(text: &str) -> Name {
    Name {
        text: text.to_owned(),
        span: Span::default(),
    }
}

fn expr(node: ExprNode) -> Expr {
    Expr {
        node,
        span: Span::default(),
    }
}

fn unit() -> Expr {
    expr(ExprNode::Unit)
}

fn named(text: &str) -> Expr {
    expr(ExprNode::Name(text.to_owned()))
}

fn route(target: &str) -> Route {
    Route {
        set: Vec::new(),
        exit: Exit::Next(name(target)),
        span: Span::default(),
    }
}

fn terminal() -> Route {
    Route {
        set: Vec::new(),
        exit: Exit::Succeed(unit()),
        span: Span::default(),
    }
}

fn state(name_text: &str, kind: StateKind) -> State {
    State {
        name: name(name_text),
        uses: Vec::new(),
        sets: Vec::new(),
        asserts: Vec::new(),
        kind,
        span: Span::default(),
    }
}

fn pass(name_text: &str, target: &str) -> State {
    state(name_text, StateKind::Pass(route(target)))
}

fn succeed(name_text: &str) -> State {
    state(name_text, StateKind::Succeed(unit()))
}

fn outcomes(ok: Route, handler: Option<&str>) -> Outcomes {
    Outcomes {
        ok,
        handlers: handler
            .into_iter()
            .map(|target| Handler {
                on: Errors::All,
                class: name("ordinary"),
                next: name(target),
                span: Span::default(),
            })
            .collect(),
    }
}

fn observe(name_text: &str, ok: Route, handler: Option<&str>) -> State {
    state(
        name_text,
        StateKind::Observe {
            kind: ObserveKind::Random,
            outcomes: outcomes(ok, handler),
        },
    )
}

fn graph(name_text: &str, start: &str, states: Vec<State>) -> Graph {
    Graph {
        name: name(name_text),
        input: name("unit"),
        result: name("unit"),
        start: name(start),
        requires: Vec::new(),
        ensures: Vec::new(),
        states,
        span: Span::default(),
    }
}

fn program(graphs: Vec<Graph>) -> Program {
    Program {
        header: Header {
            name: name("demo"),
            runtime: Runtime::Dag,
            to_seconds: 1,
            max_bytes: 1024,
            root: name("main"),
            span: Span::default(),
        },
        trigger: Trigger {
            kind: TriggerKind::Manual,
            span: Span::default(),
        },
        types: Vec::new(),
        consts: Vec::new(),
        graphs,
        comments: Vec::new(),
    }
}

fn codes(program: &Program) -> Vec<Code> {
    graphs::analyze(program)
        .findings
        .into_iter()
        .map(|finding| finding.code)
        .collect()
}

fn findings(program: &Program) -> Vec<crate::diag::Finding> {
    graphs::analyze(program).findings
}

#[test]
fn forced_start_does_not_hide_a_normal_cycle() {
    let program = program(vec![graph(
        "main",
        "a",
        vec![pass("a", "b"), pass("b", "a")],
    )]);
    assert!(codes(&program).contains(&Code::Cycle));
}

#[test]
fn every_choice_route_must_reach_an_exit() {
    let mut mixed = state(
        "choose",
        StateKind::Choice {
            whens: vec![When {
                cond: expr(ExprNode::Bool(true)),
                route: terminal(),
            }],
            otherwise: route("open"),
        },
    );
    mixed.name = name("choose");
    let broken = program(vec![graph(
        "main",
        "choose",
        vec![mixed, pass("open", "open")],
    )]);
    let found = findings(&broken);
    assert!(
        found
            .iter()
            .any(|finding| { finding.code == Code::Target && finding.rule == "every_path_ends" })
    );

    let completed = program(vec![graph(
        "main",
        "choose",
        vec![state(
            "choose",
            StateKind::Choice {
                whens: vec![When {
                    cond: expr(ExprNode::Bool(true)),
                    route: terminal(),
                }],
                otherwise: terminal(),
            },
        )],
    )]);
    assert!(codes(&completed).is_empty());
}

#[test]
fn handler_back_edges_reach_states_without_making_next_cyclic() {
    let program = program(vec![graph(
        "main",
        "work",
        vec![
            observe("work", route("done"), Some("recover")),
            pass("recover", "done"),
            succeed("done"),
        ],
    )]);
    let analysis = graphs::analyze(&program);
    assert!(analysis.findings.is_empty(), "{:?}", analysis.findings);
    let structure = analysis.structure(BTreeMap::new());
    let main = structure.graphs.get("main").map(|graph| &graph.states);
    let incoming = main
        .and_then(|states| states.get("recover"))
        .map(|state| &state.incoming);
    assert!(
        incoming
            .into_iter()
            .flatten()
            .any(|edge| edge.handler && edge.from == "work")
    );
}

#[test]
fn missing_ok_target_names_the_ok_field() {
    let program = program(vec![graph(
        "main",
        "work",
        vec![
            observe("work", route("missing"), Some("stop")),
            state(
                "stop",
                StateKind::Fail {
                    err: unit(),
                    cause: unit(),
                },
            ),
        ],
    )]);
    let found = findings(&program);
    assert_eq!(
        found
            .iter()
            .find(|finding| finding.code == Code::Target)
            .map(|finding| finding.field.as_str()),
        Some("ok")
    );
}

#[test]
fn normal_edge_to_error_state_is_a_handler_error() {
    let mut error_state = pass("recover", "done");
    error_state.kind = StateKind::Pass(Route {
        set: vec![Binding {
            name: name("seen"),
            value: named("err"),
        }],
        exit: Exit::Next(name("done")),
        span: Span::default(),
    });
    let program = program(vec![graph(
        "main",
        "start",
        vec![pass("start", "recover"), error_state, succeed("done")],
    )]);
    let found = findings(&program);
    assert!(
        found
            .iter()
            .any(|finding| { finding.code == Code::Handler && finding.field == "next" })
    );
}

#[test]
fn handler_must_target_a_state_that_accepts_errors() {
    let program = program(vec![graph(
        "main",
        "work",
        vec![
            observe("work", terminal(), Some("waiting")),
            state(
                "waiting",
                StateKind::WaitFor {
                    dur: unit(),
                    next: name("done"),
                },
            ),
            succeed("done"),
        ],
    )]);
    assert!(codes(&program).contains(&Code::Handler));
}

#[test]
fn graph_tree_order_and_children_are_canonical() {
    let child = graph("child", "done", vec![succeed("done")]);
    let parallel = state(
        "fan_out",
        StateKind::Parallel(Box::new(Parallel {
            branches: vec![Branch {
                id: name("one"),
                graph: name("child"),
                arg: unit(),
            }],
            join: Join::List,
            settle: true,
            repeat: Vec::new(),
            outcomes: outcomes(terminal(), Some("stop")),
        })),
    );
    let root = graph(
        "main",
        "fan_out",
        vec![
            parallel,
            state(
                "stop",
                StateKind::Fail {
                    err: unit(),
                    cause: unit(),
                },
            ),
        ],
    );
    let analysis = graphs::analyze(&program(vec![root, child]));
    assert!(analysis.findings.is_empty(), "{:?}", analysis.findings);
    let structure = analysis.structure(BTreeMap::new());
    assert_eq!(structure.graph_order, ["main", "child"]);
    assert_eq!(
        structure.graphs.get("main").map(|graph| graph
            .children
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()),
        Some(vec!["child"])
    );
    assert_eq!(
        structure
            .graphs
            .get("child")
            .and_then(|graph| graph.parent.as_deref()),
        Some("main")
    );
}

#[test]
fn decimal_and_text_literals_have_different_equal_forms() {
    let decimal = expr(ExprNode::Decimal("1.0".to_owned()));
    let text = expr(ExprNode::Text("1.0".to_owned()));
    assert_ne!(claims::canonical(&decimal), claims::canonical(&text));
}

#[test]
fn case_and_macro_bound_names_are_not_free_reads() {
    let case = expr(ExprNode::Case {
        subject: Box::new(named("shape")),
        arms: vec![Arm {
            pattern: CasePattern::Alternative {
                name: name("some"),
                bind: Some(name("value")),
            },
            value: named("value"),
        }],
    });
    assert!(!claims::expr_reads(&case, "value"));

    let macro_ = expr(ExprNode::Macro {
        on: Box::new(named("items")),
        op: MacroOp::Map,
        bind: name("value"),
        body: Box::new(named("value")),
    });
    assert!(!claims::expr_reads(&macro_, "value"));
}

fn assertion(claim: Claim, root: &str) -> Assertion {
    Assertion {
        claim,
        cond: named(root),
        span: Span::default(),
    }
}

#[test]
fn check_accepts_a_minimal_graph_without_running_the_parser() {
    let mut done = succeed("done");
    done.asserts
        .extend([assertion(Claim::Never, "in"), assertion(Claim::Assert, "v")]);
    let mut main = graph("main", "done", vec![done]);
    main.requires.push(assertion(Claim::Requires, "in"));
    main.ensures.push(assertion(Claim::Ensures, "out"));
    let minimal = program(vec![main]);
    assert!(super::check(&minimal, &Density::default()).is_ok());
}
