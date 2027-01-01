use super::*;

const FORK: &str = include_str!("../../tests/fixtures/contracts/fork.json");
const LABEL: &str = include_str!("../../tests/fixtures/contracts/label.json");
const DIVIDE: &str = include_str!("../../tests/fixtures/contracts/divide.json");
const SCORE: &str = include_str!("../../tests/fixtures/contracts/score.json");
const CENSUS: &str = include_str!("../../tests/fixtures/contracts/census.json");
const REVIEW: &str = include_str!("../../tests/fixtures/contracts/review-flow.json");
const CHILD: &str = include_str!("../../tests/fixtures/contracts/children.json");

fn verify(raw: &str) -> R<Cost> {
    let host = Json::parse(raw)?;
    let mut p = Proof::new(20_000_000)?;
    let (_, _, cost) = compile(host.key("approved")?.text()?, &host, &mut p)?;
    Ok(cost)
}

fn refuse(raw: &str, pairs: &[(&str, &str)]) {
    for (before, after) in pairs {
        let changed = raw.replacen(before, after, 1);
        assert_ne!(changed, raw);
        assert!(verify(&changed).is_err(), "{before} -> {after}");
    }
}

#[test]
fn mutation_requires_fence() {
    assert!(verify(FORK).is_ok());
    refuse(
        FORK,
        &[
            ("\"fence\": true", "\"fence\": false"),
            ("\"dedup\": true", "\"dedup\": false"),
            ("ctx.task.token", "none"),
            ("logical", "none"),
            ("10s,3s", "10s,10s"),
            ("[compute]", "[alias]"),
            ("[Timeout]", "[Revoked]"),
            ("[Timeout]", "[Timeout,Timeout]"),
            ("first=local", "second=local"),
            ("second=worker", "second=local"),
        ],
    );
}

#[test]
fn closed_effect_contract() {
    assert!(verify(LABEL).is_ok());
    refuse(
        LABEL,
        &[
            ("https://", "http://"),
            (
                "\"headers\": {}",
                "\"headers\": {\"hdr\":\"AuThOrIzAtIoN\"}",
            ),
            ("\"public\": true", "\"public\": false"),
            ("15s,none", "61s,none"),
            ("ops,[report]", "ops,[wrong]"),
            ("502..504,Socket", "502..504,504"),
            ("502..504", "504..502"),
            ("err([*]", "err([Timeout]"),
            ("rate([429],5s,2)", "rate([429],5s,101)"),
        ],
    );
}

#[test]
fn scope_and_edges() {
    assert!(verify(SCORE).is_ok());
    refuse(
        SCORE,
        &[
            ("-> decide", "-> score"),
            ("-> finish", "-> missing"),
            ("-> finish", "-> decide"),
            ("let label=", "let foo="),
            ("<=10000", "<=9999"),
            ("in.limit:", "in.wrong:"),
            ("fold(0,a+x)", "fold(0,a+1/0)"),
            ("v.points", "v.unknown"),
        ],
    );
    assert!(verify(DIVIDE).is_ok());
    refuse(DIVIDE, &[("<=0", "<0"), ("<=0", ">0")]);
}

#[test]
fn map_rank_and_isolation() -> R<()> {
    need(verify(CENSUS)?.work == 3_322_221, "E_COUNT")?;
    need(verify(CENSUS)?.lanes == 50, "E_COUNT")?;
    need(verify(REVIEW)?.work == 118_000_021, "E_COUNT")?;
    need(verify(CHILD)?.sends == 502, "E_COUNT")?;
    refuse(
        CENSUS,
        &[
            ("in+1", "in+2"),
            ("loop(12", "loop(13"),
            ("items(in)", "items(missing)"),
            ("100,10,0", "100,101,0"),
            ("\"worker_lanes\": 10000", "\"worker_lanes\": 49"),
        ],
    );
    refuse(
        CHILD,
        &[
            ("source(records,[read],5s,{})", "items(in)"),
            ("batch(10,4096", "batch(10,1"),
            ("item,batch", "in,batch"),
        ],
    );
    Ok(())
}

#[test]
fn bound_elapsed_seconds() {
    assert!(verify(&FORK.replace("wait(1)", "wait(4294967295)")).is_ok());
    refuse(
        FORK,
        &[
            ("wait(1)", "wait(4294967296)"),
            ("wait(1)", "wait(4294967295+1)"),
            ("wait(1)", "wait(-1)"),
        ],
    );
    refuse(LABEL, &[("\"timeout\": 15", "\"timeout\": 4294967296")]);
}
