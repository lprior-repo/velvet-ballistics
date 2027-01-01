#![forbid(unsafe_code)]
use std::path::Path;
use velvet_compiler::{Check, Json, Proof, Ty, compile, need, verify};
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
fn pair(name: &str) -> Check<(String, String)> {
    let s = std::fs::read_to_string(Path::new(ROOT).join("examples").join(format!("{name}.vl")))
        .map_err(|_| "E_SOURCE")?;
    let m = std::fs::read_to_string(
        Path::new(ROOT)
            .join("contracts")
            .join(format!("{name}.json")),
    )
    .map_err(|_| "E_HOST")?;
    Ok((s, m))
}
#[test]
fn portfolio() -> Check<()> {
    for name in [
        "diamond",
        "hierarchy",
        "stream",
        "lattice",
        "traverse",
        "publish",
        "quorum",
        "impact",
        "children",
        "fork",
        "observe",
        "census",
        "review-flow",
        "score",
        "single",
        "predicate",
        "divide",
        "invert",
        "label",
    ] {
        eprintln!("{name}");
        let (s, m) = pair(name)?;
        let a = compile(&s, &m)?;
        eprintln!("{:?}, {} goals", a.cost, a.proof.count());
        need(a.proof.count() > 0, "E_EMPTY")?;
        verify(&s, &m, a.bytes())?;
        let mut changed = a.bytes().to_vec();
        changed.push(1);
        need(verify(&s, &m, &changed).is_err(), "E_STALE")?;
        need(verify(&s, &format!("{m} "), a.bytes()).is_err(), "E_STALE")?;
    }
    Ok(())
}
#[test]
fn untrusted_contracts() {
    for s in [
        r#"{"x":1,"\u0078":2}"#,
        r#"{"v":true,}"#,
        "[1,]",
        "{}{}",
        "-0",
        "1.0",
        "[01]",
        "[1e6]",
    ] {
        assert!(Json::parse(s).is_err(), "{s}");
    }
    assert!(Json::parse(&format!("{}0{}", "[".repeat(49), "]".repeat(49))).is_err());
    assert!(Ty::Tuple(Vec::new()).fits(10).is_err());
}
#[test]
fn witness() -> Check<()> {
    let mut p = Proof::new(500_000)?;
    p.goal("scaled", &[&[0, 3]], &[0, 1])?;
    need(p.goal("strict", &[&[0, 3]], &[-1, 1]).is_err(), "E_FALSE")?;
    need(
        p.goal("contradiction", &[&[0, 1], &[-1, -1]], &[-1, 0])
            .is_err(),
        "E_FALSE",
    )?;
    need(
        p.goal("no-integer", &[&[-1, 2], &[1, -2]], &[1, 0])
            .is_err(),
        "E_FALSE",
    )?;
    need(
        p.goal("rank", &[&[0, 1, 0], &[11, -1, 0]], &[-1, -1, 1])
            .is_err(),
        "E_FALSE",
    )?;
    p.rank("rank", 12)?;
    Ok(())
}

#[test]
fn nested_statement_cost() -> Check<()> {
    let (s, m) = pair("quorum")?;
    let reduced = m.replace("20000000", "2000");
    need(compile(&s, &reduced).is_err(), "E_CHILD_FUEL")
}

#[test]
fn platform_budget() -> Check<()> {
    use velvet_compiler::platform::assure;
    let (s, m) = pair("impact")?;
    let j = include_str!("fixtures/envelope.json");
    let e = assure(&s, &m, j)?;
    need(
        (e.memory, e.journal, e.elapsed_us) == (67786, 90752, 80800),
        "E_PRICE",
    )?;
    for price in [
        j.replace("1048576", "67785"),
        j.replace("2048", "0"),
        j.replace("100,", "1000000,"),
        j.replace("128,", "4294967296,"),
    ] {
        need(assure(&s, &m, &price).is_err(), "E_LIMIT")?;
    }
    Ok(())
}

#[test]
fn child_waits_are_charged_before_admission() -> Check<()> {
    let (src, host) = pair("quorum")?;
    let prices = include_str!("fixtures/envelope.json");
    let delayed = host.replace(
        "grade: return in",
        r"grade: wait(4) -> last\nlast: return in",
    );
    let e = velvet_compiler::platform::assure(&src, &delayed, prices)?;
    need(e.elapsed_us == 24_020_600, "E_TIME")?;
    let excessive = delayed.replace("wait(4)", "wait(6)");
    need(
        velvet_compiler::platform::assure(&src, &excessive, prices).is_err(),
        "E_TIME",
    )
}

#[test]
fn counter_tables_use_source_limits() -> Check<()> {
    use velvet_compiler::flow::{counters, verify_counters};
    let (s, m) = pair("review-flow")?;
    let mut cert = counters(&s, &m)?.wire;
    verify_counters(&s, &m, &cert)?;
    let (other, policy) = pair("census")?;
    need(verify_counters(&other, &policy, &cert).is_err(), "E_STALE")?;
    cert.push(0);
    need(verify_counters(&s, &m, &cert).is_err(), "E_TRAILING")
}

#[test]
fn audit_binds_model_labels_prices_and_rollup() -> Check<()> {
    let (src, host) = pair("impact")?;
    let labels = include_str!("fixtures/public.json");
    let relation = include_str!("fixtures/relation.json");
    let prices = include_str!("fixtures/envelope.json");
    let mut q = velvet_compiler::audit::Request {
        source: &src,
        host: &host,
        labels,
        relation,
        prices,
    };
    let artifact = q.prove()?;
    q.verify(&artifact)?;
    let new = relation.replace("silent", "visible");
    q.relation = &new;
    need(q.verify(&artifact).is_err(), "E_STALE")?;
    q.relation = relation;
    let high = labels.replace("input\":0", "input\":1");
    q.labels = &high;
    need(q.prove().is_err(), "E_IFC")?;
    q.labels = labels;
    let changed = prices.replace("4096", "4097");
    q.prices = &changed;
    need(q.verify(&artifact).is_err(), "E_STALE")
}
