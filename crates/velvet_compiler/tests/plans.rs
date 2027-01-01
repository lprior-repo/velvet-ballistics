#![forbid(unsafe_code)]
//! The host is independently re-pinned for each semantic negative control.
use velvet_compiler::{Check, Cost, Json, compile, need};

const DIAMOND: &str = include_str!("fixtures/contracts/diamond.json");
const VOTE: &str = include_str!("fixtures/contracts/quorum.json");
const PUBLISH: &str = include_str!("fixtures/contracts/publish.json");
const FORK: &str = include_str!("fixtures/contracts/fork.json");
const ERROR: &str =
    r#"["record",{"cause":["text",0,256],"class":["text",1,64],"code":["text",1,64]}]"#;
const VALUE: &str = r#"["int",0,10]"#;
const INPUT: &str = r#"["int",0,100]"#;
const PAIR: &str = r#"["list",2,2,["int",0,100]]"#;

fn check(host: &str) -> Check<Cost> {
    let parsed = Json::parse(host)?;
    let source = parsed.key("approved")?.text()?;
    Ok(compile(source, host)?.cost)
}

fn reject(host: &str, changes: &[(&str, &str, &str)]) -> Check<()> {
    for (old, new, expected) in changes {
        let altered = host.replacen(old, new, 1);
        need(altered != host, "E_TEST_MUTATION")?;
        let result = check(&altered);
        if result != Err(*expected) {
            eprintln!("{old} -> {new}: expected {expected}, got {result:?}");
            return Err("E_FALSE_ACCEPT_OR_DIAGNOSTIC");
        }
    }
    Ok(())
}

#[test]
fn reachability_and_private_names() -> Check<()> {
    reject(
        DIAMOND,
        &[
            ("calc(in", "calc(seed", "E_REFERENCE"),
            ("calc(in", "calc(total", "E_REFERENCE"),
            ("calc(seed", "calc(other", "E_REFERENCE"),
            ("let right", "let left", "E_SHADOW"),
            ("left,right", "left,left", "E_DUPLICATE"),
            ("let seed", "let in", "E_SHADOW"),
            ("return total", "return seed", "E_POST"),
            (
                "let total=",
                r"let ghost=calc(in,x)\nlet total=",
                "E_UNUSED",
            ),
            ("calc(pair", "calc(pair.0", "E_PRIVATE"),
        ],
    )?;
    let hidden = DIAMOND.replace("calc(in,x+1)", "calc(in,x+1)|>calc(x)");
    check(&hidden)?;
    reject(
        &hidden,
        &[("calc(seed,x*3)", "calc(seed.0,x*3)", "E_PRIVATE")],
    )
}

#[test]
fn sum_all_producer_charges_once() -> Check<()> {
    let actual = check(DIAMOND)?;
    need(
        actual
            == Cost {
                work: 7,
                lanes: 5,
                space: 56,
                sends: 0,
            },
        "E_DOUBLE_COUNT",
    )?;
    let exact = DIAMOND
        .replace("1000000000000000", "7")
        .replace("\"space\": 7", "\"space\": 56")
        .replace("\"lanes\": 100000", "\"lanes\": 5");
    need(check(&exact)? == actual, "E_EXACT")?;
    reject(
        &exact,
        &[
            ("\"work\": 7", "\"work\": 6", "E_BUDGET"),
            ("\"lanes\": 5", "\"lanes\": 4", "E_BUDGET"),
            ("\"space\": 56", "\"space\": 55", "E_BUDGET"),
            ("\"seconds\": 3600", "\"seconds\": 29", "E_LIMIT"),
            (
                "\"max_bytes\": 268435456",
                "\"max_bytes\": 1048575",
                "E_LIMIT",
            ),
            ("50000000", "1", "E_FUEL"),
        ],
    )
}

fn join(op: &str, ty: &str) -> Check<String> {
    let (head, _) = VOTE.rsplit_once("\"out\":").ok_or("E_TEST_OUT")?;
    let host = format!("{head}\"out\":{ty}}}}}");
    Ok(host.replace("quorum(2,a,b,c)", &format!("{op}(a,b,c)")))
}

#[test]
fn joins_charge_pending_work_and_obey_cardinality() -> Check<()> {
    let votes = check(VOTE)?;
    let scalar = format!(r#"["result",{VALUE},{ERROR}]"#);
    let settle = format!(r#"["list",3,3,{scalar}]"#);
    let all = format!(r#"["result",["list",3,3,{VALUE}],{ERROR}]"#);
    for (op, ty) in [
        ("any", &scalar),
        ("priority", &scalar),
        ("first", &scalar),
        ("settle", &settle),
        ("all", &all),
    ] {
        let t = check(&join(op, ty)?)?;
        need(t.work == votes.work && t.lanes == votes.lanes, "E_PENDING")?;
    }
    reject(
        VOTE,
        &[
            ("2,a,b,c", "4,a,b,c", "E_JOIN"),
            ("2,a,b,c", "0,a,b,c", "E_RANGE"),
            ("2,a,b,c", "2,a,b,a,c", "E_DUPLICATE"),
            ("2,a,b,c", "2,a,in,c", "E_JOIN"),
            ("2,a,b,c", "1,a", "E_ARITY"),
            ("2,a,b,c", "1,a,b,c", "E_POST"),
            ("judge_a", "judge_c", "E_GRANT"),
            ("5s,4096", "31s,4096", "E_DEADLINE"),
            ("20000000", "50000001", "E_CHILD_FUEL"),
            ("20000000", "1", "E_CHILD_FUEL"),
            ("vl-proof-1", "vl-plan-1.5", "E_PROFILE"),
            (
                "domains\": {}",
                "domains\": {\"fake\":\"write\"}",
                "E_DOMAINS",
            ),
        ],
    )
}

fn host(child: &str, domains: &str, input: &str) -> String {
    format!(
        r#"{{
    "approved":"flow p(90s,1048576,main)\nfn main(in:arg)->out@plan\nlet result=run(in,fork)\nreturn result\n",
    "grants":{{"result":{{"alias":"fork","domains":{{{domains}}},"flow":{child}}}}},
    "profile":"vl-plan-1.5",
    "limits":{{"fuel":50000000,"seconds":90,"max_bytes":1048576,"work":50000,
        "lanes":8,"space":200000000,"sends":4}},
    "types":{{"arg":{input},"out":["result",{PAIR},{ERROR}]}}
    }}"#
    )
}

const STORE: &str = r#""worker.call.task":"store""#;

#[test]
fn import_timeout_domain_coverage_and_attempts() -> Check<()> {
    let outer = host(FORK, STORE, INPUT);
    need(check(&outer)?.sends == 2, "E_SENDS")?;
    reject(
        &outer,
        &[
            ("p(90s", "p(89s", "E_DEADLINE"),
            (STORE, r#""alias.call.task":"store""#, "E_KEY"),
            (STORE, "", "E_DOMAINS"),
            ("sends\":4", "sends\":1", "E_BUDGET"),
        ],
    )
}

#[test]
fn conflicting_effects_within_one_child() -> Check<()> {
    let (start, tail) = FORK.split_once("fn local").ok_or("E_LOCAL")?;
    let (_, worker) = tail.split_once("fn worker").ok_or("E_WORKER")?;
    let (body, _) = worker.split_once("\",").ok_or("E_WORKER_BODY")?;
    let child = format!("{start}fn local{body}fn worker{worker}");
    let (pre, rest) = child.split_once("\"worker.call.task\":").ok_or("E_GRANT")?;
    let (grant, _) = rest.split_once("\n  },").ok_or("E_GRANT_BODY")?;
    let twice = format!("{pre}\"local.call.task\":{grant},\"worker.call.task\":{rest}");
    let domains = format!(r#"{STORE},"local.call.task":"other""#);
    let good = host(&twice, &domains, INPUT);
    need(check(&good)?.sends == 4, "E_BOTH_BRANCHES")?;
    reject(&good, &[("other", "store", "E_INTERFERENCE")])
}

#[test]
fn map_writes_require_an_isolation_proof() -> Check<()> {
    let (start, tail) = FORK.split_once("fn local").ok_or("E_LOCAL")?;
    let (_, worker) = tail.split_once("fn worker").ok_or("E_WORKER")?;
    let child = format!("{start}fn worker{worker}")
        .replace("in:number)->pair", "in:pair)->pair")
        .replace("\"root\": \"number\"", "\"root\": \"pair\"")
        .replace(
            "parallel(first=local(in),second=worker(in))",
            "map(lane,jobs,2,1,0,0,items(in),item,none,worker,collect)",
        );
    let good = host(&child, STORE, PAIR);
    need(check(&good)?.sends == 4, "E_SERIAL_BUDGET")?;
    reject(&good, &[("jobs,2,1", "jobs,2,2", "E_MAP_WRITE")])
}

#[test]
fn snapshot_publication_contract() -> Check<()> {
    need(check(PUBLISH)?.sends == 1, "E_PUBLISH")?;
    for field in ["dedup", "fence", "retain", "atomic"] {
        reject(
            PUBLISH,
            &[(
                &format!("{field}\": true"),
                &format!("{field}\": false"),
                "E_PUBLICATION",
            )],
        )?;
    }
    reject(
        PUBLISH,
        &[
            ("publish(compact", "publish(in", "E_COMPACTION"),
            ("manifest)", "changed)", "E_GRANT"),
            ("epoch_1", "bad/name", "E_IDENT"),
            ("sends\": 1000000000", "sends\": 0", "E_BUDGET"),
        ],
    )
}
