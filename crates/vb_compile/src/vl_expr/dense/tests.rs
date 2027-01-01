use super::{Ty, expand_score, prove_score};

const DEMO: &str = include_str!("score.vl");

#[test]
fn canonical_graph() {
    assert_eq!(
        expand_score(DEMO).as_deref(),
        Ok(include_str!("score.flow"))
    );
    assert_eq!(prove_score(DEMO), Ok(Ty::Int(0, 10000)));
}

#[test]
fn valid_types_do_not_pin_behavior() {
    for guard in ["true", "points>80", "points>=0", "points==80"] {
        let other = DEMO.replace("points>=80", guard);
        assert!(expand_score(&other).is_ok());
        assert_eq!(prove_score(&other), Err("E_POLICY"));
    }
}

#[test]
fn exact_reads_are_derived_for_each_node() -> Result<(), &'static str> {
    let extra = "  let cutoff:(int&>=0&<=100)=in.limit\n  let points:";
    let program = DEMO
        .replace("in.limit", "cutoff")
        .replace("  let points:", extra);
    let flow = expand_score(&program)?;
    assert!(flow.contains("node s1 kind=pass uses=[cutoff,in.rows]"));
    assert!(flow.contains("x.score>=v.cutoff"));
    assert!(flow.contains("set=[cutoff=in.limit] next=s1"));
    assert_eq!(prove_score(&program), Err("E_POLICY"));
    Ok(())
}

#[test]
fn no_escape() {
    for (key, bad) in [
        ("points:", "x:"),
        ("points:", "map:"),
        ("points:", "label:"),
        ("points>=", "v.points>="),
        ("points>=", "unknown>="),
        ("in.limit", "points"),
        ("in.limit", "ctx.task.token"),
        ("int&>=0&<=10000", "int&>=0&<=9999"),
        ("<=10000", "<=10001"),
        ("fold(0,a+x)", "fold(0,a+x+x)"),
        ("|>map", "|>invoke"),
        ("ship", "skip"),
        (",False->\"hold\"", ""),
        ("\n}", "\n}\n}"),
    ] {
        assert!(expand_score(&DEMO.replace(key, bad)).is_err(), "{bad}");
    }
}
