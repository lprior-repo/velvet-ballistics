use super::compile_batch;
const SOURCE: &str = include_str!("../../examples/dense/review.vl");

#[test]
fn budgets_and_bypasses() -> Result<(), &'static str> {
    for (from, to) in [
        ("1000000", "1000001"),
        ("conc=10000", "conc=10001"),
        ("conc=10000", "conc=0"),
        ("max=8", "max=9"),
        ("max=8", "max=08"),
        ("max=8", "max=0"),
        ("max=8", "max=4294967296"),
        ("max=8", "max=8 max=1"),
        ("deny", "allow"),
        ("lane", "child_run"),
        ("qa1_owner", "eval"),
        ("sets=[]", "sets=[] recover=ack"),
        ("conc=", "idem=unsafe_ack conc="),
        ("start=round", "start=batch"),
        ("uses=[]", "uses=[outer]"),
    ] {
        if compile_batch(SOURCE.replace(from, to).as_bytes()).is_ok() {
            return Err("bypass");
        }
    }
    Ok(())
}

#[test]
fn early_exit_exhaustion_and_order() -> Result<(), &'static str> {
    let s = SOURCE
        .replace("1000000", "3")
        .replace("10000", "2")
        .replace("max=8", "max=2");
    let plan = compile_batch(s.as_bytes())?;
    let mut output = [99; 3];
    let calls = plan.execute(&[9, 11, 13, 0, 0, 0], &mut output)?;
    if output != [2, 1, 0] || calls != 5 {
        return Err("loop or order");
    }
    for input in [&[11, 16, 0, 0, 0, 0][..], &[0; 5], &[0; 8], &[0; 4]] {
        if plan.execute(input, &mut output).is_ok() || output != [2, 1, 0] {
            return Err("partial output");
        }
    }
    if plan.execute(&[], &mut [])? != 0 {
        return Err("empty");
    }
    Ok(())
}

#[test]
fn maximum_work() -> Result<(), &'static str> {
    let plan = compile_batch(SOURCE.as_bytes())?;
    let input = vec![9; 8_000_000];
    let mut output = vec![255; 1_000_000];
    if plan.execute(&input, &mut output)? != 8_000_000 || output.iter().any(|b| *b != 0) {
        return Err("max load");
    }
    Ok(())
}

#[test]
fn map_agrees_with_checked_workflow_on_every_row() -> Result<(), String> {
    let gate = super::compile(include_bytes!("../../examples/dense/gate.vl"))?;
    let plan = compile_batch(SOURCE.replace("max=8", "max=1").as_bytes())?;
    let rows: Vec<_> = (0..16).collect();
    let mut out = [0; 16];
    if plan.execute(&rows, &mut out)? != 16 {
        return Err("work mismatch".into());
    }
    for (row, result) in rows.into_iter().zip(out) {
        if result != u8::from(gate.decide(row).map_err(|_| "decision failed")?) {
            return Err("gate drift".into());
        }
    }
    Ok(())
}

#[test]
fn effectful_source_is_never_admitted() -> Result<(), &'static str> {
    let gate = include_str!("../../examples/dense/gate.vl");
    for forbidden in [
        "$eval(in.code)",
        "$now()",
        "read_secret(in.key)",
        "uuid()",
        "task(in.url)",
        "map(in.rows,x=>send(x))",
        "false&&fetch(in.url)",
    ] {
        let formula = gate.replace("in.clean", forbidden);
        let loop_test = SOURCE.replace("qa1_owner", forbidden);
        if super::compile(formula.as_bytes()).is_ok() || compile_batch(loop_test.as_bytes()).is_ok()
        {
            return Err("unexpected expression accepted");
        }
    }
    Ok(())
}
