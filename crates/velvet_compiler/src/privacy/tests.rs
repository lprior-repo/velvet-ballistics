use super::*;

const DIVIDE: &str = include_str!("../../tests/fixtures/contracts/divide.json");
const REVIEW: &str = include_str!("../../tests/fixtures/contracts/review-flow.json");
const IMPACT: &str = include_str!("../../tests/fixtures/contracts/impact.json");
const LABEL: &str = include_str!("../../tests/fixtures/contracts/label.json");
const FORK: &str = include_str!("../../tests/fixtures/contracts/fork.json");
const OBSERVE: &str = include_str!("../../tests/fixtures/contracts/observe.json");
const PUBLISH: &str = include_str!("../../tests/fixtures/contracts/publish.json");

fn policy(input: i64, sources: &str) -> String {
    format!(
        r#"{{"profile":"vl-ifc-1","input":{input},"sources":{{{sources}}},"result":7,"error":7,"trace":7}}"#
    )
}

fn run(host: &str, policy: &str) -> Check<u64> {
    let contract = Json::parse(host)?;
    check(contract.key("approved")?.text()?, host, policy)
}

#[test]
fn control_failure_and_trace_are_observable() {
    for program in [DIVIDE, REVIEW, IMPACT] {
        let high = policy(3, "");
        assert_eq!(run(program, &high), Ok(3));
        for (key, message) in [
            ("result", "E_IFC_RESULT"),
            ("error", "E_IFC_ERROR"),
            ("trace", "E_IFC_TRACE"),
        ] {
            let low = high.replace(&format!(r#""{key}":7"#), &format!(r#""{key}":4"#));
            assert_eq!(run(program, &low), Err(message));
        }
    }
}

#[test]
fn grant_and_observation_names_are_exact() {
    for (host, fields) in [
        (
            LABEL,
            r#""grant/main.fetch.http":0,"grant/main.stop.report":0"#,
        ),
        (FORK, r#""grant/worker.call.task":0"#),
        (OBSERVE, r#""observe/main.stamp":0"#),
        (PUBLISH, r#""grant/result":0"#),
    ] {
        assert_eq!(run(host, &policy(0, fields)), Ok(0));
        assert_eq!(run(host, &policy(1, fields)), Err("E_IFC_PUBLIC"));
        assert_eq!(run(host, &policy(0, "")), Err("E_IFC_SOURCE"));
        assert_eq!(
            run(host, &policy(0, &fields.replace(":0", ":1"))),
            Err("E_IFC_PUBLIC")
        );
    }
}

#[test]
fn inherited_observation_cannot_be_omitted() {
    let plan = r#"{
        "approved":"flow demo(30s,4096,main)\nfn main(in:arg)->out@plan\nlet result=run(in,stamp)\nreturn result\n",
        "grants":{"result":{"alias":"stamp","domains":{},"flow":CHILD}},
        "limits":{"fuel":50000000,"lanes":100000,"max_bytes":268435456,
                  "seconds":3600,"sends":1000000000,"space":1000000000000000,"work":1000000000000000},
        "profile":"vl-plan-1.5",
        "types":{"arg":["record",{}],"out":["result",["text",0,42],
          ["record",{"cause":["text",0,256],"class":["text",1,64],"code":["text",1,64]}]]}
    }"#.replace("CHILD", OBSERVE);
    let field = r#""run/result/observe/main.stamp":0"#;
    assert_eq!(run(&plan, &policy(0, field)), Ok(0));
    assert_eq!(run(&plan, &policy(1, field)), Err("E_IFC_PUBLIC"));
    assert_eq!(run(&plan, &policy(0, "")), Err("E_IFC_SOURCE"));
    let wrong = field.replace("result", "other");
    assert_eq!(run(&plan, &policy(0, &wrong)), Err("E_IFC_SOURCE"));
}

#[test]
fn closed_policy_and_pinned_inputs() {
    assert_eq!(run(DIVIDE, &policy(-1, "")), Err("E_IFC_MASK"));
    assert_eq!(
        run(DIVIDE, &policy(0, r#""grant/fake":0"#)),
        Err("E_IFC_SOURCE")
    );
    let extra = policy(0, "").replace(r#""input":0"#, r#""input":0,"allow":true"#);
    assert_eq!(run(DIVIDE, &extra), Err("E_KEYS"));
    assert_eq!(
        check("different\n", DIVIDE, &policy(0, "")),
        Err("E_POLICY")
    );
}

#[test]
fn exhaust_four_compartments() {
    for a in 0..16 {
        for b in 0..16 {
            for clearance in 0..16 {
                let permits = law::permits(law::join(a, b), clearance);
                let covered = [1, 2, 4, 8]
                    .into_iter()
                    .all(|bit| (a & bit == 0 && b & bit == 0) || clearance & bit != 0);
                assert_eq!(permits, covered);
            }
        }
    }
}

#[test]
fn public_observations_include_future_divergence() {
    let source = include_str!("../../tests/fixtures/examples/observe.vl");
    let labels = policy(0, r#""observe/main.stamp":0"#).replace(":7", ":0");
    let model = r#"{"profile":"vl-relation-1","sources":["observe/main.stamp"],
        "events":["request","timeout"],"states":[
        [0,[["ok",2],["expired",0]]],[0,[["ok",3],["expired",1]]],
        [1,[["later",2],["expired",2]]],[1,[["later",3],["expired",3]]]]}"#;
    let decide = |raw: &str| public(source, OBSERVE, &labels, raw);
    assert_eq!(decide(model), Ok(8));
    for (before, after) in [
        ("later", "leaked"),
        ("expired", "delayed"),
        (r#""ok",2"#, r#""ok",0"#),
        (r#""ok",2"#, r#""ok",4"#),
        ("observe/main", "observe/other"),
        (r#","timeout""#, ""),
        ("timeout", "request"),
    ] {
        assert!(decide(&model.replacen(before, after, 1)).is_err());
    }
}
