use super::*;

#[test]
fn all_points_require_distinct_nonempty_fixtures() -> Result<(), String> {
    let workflow = Workflow::IssueTriage;
    let select = CrashSelection::All;
    let first = (
        workflow,
        CrashPoint::ActionScheduled,
        CRASH_LABS
            .iter()
            .find(|row| row.1 == CrashPoint::ActionScheduled)
            .ok_or("missing scheduled")?
            .2,
    );
    let empty = (
        workflow,
        CrashPoint::ActionCompletedBeforeSlotWrite,
        &[][..],
    );
    let duplicate = (workflow, empty.1, first.2);
    for rows in [vec![&first], vec![&first, &empty], vec![&first, &duplicate]] {
        if validate_crash_rows(workflow, select, &rows).is_ok() {
            return Err("accepted partial or repeated crash fixture".into());
        }
    }
    crash_plan(workflow, select).map_err(|error| error.to_string())?;
    Ok(())
}

#[test]
fn exact_selector_requires_one_named_completion() -> Result<(), String> {
    let full = r#"{"type":"suite","event":"started","test_count":1}
{"type":"test","event":"started","name":"pkg::bin$target"}
{"type":"test","event":"ok","name":"pkg::bin$target"}
{"type":"suite","event":"ok","passed":1,"failed":0,"ignored":0}"#;
    let accepts = |text: &str| runner::confirmed(text.as_bytes(), "pkg::bin$target");
    if !accepts(full) {
        return Err("rejected complete evidence".into());
    }
    for bad in [
        String::new(),
        full.replace("target", "renamed"),
        full.repeat(2),
        full.replace("\"passed\":1", "\"passed\":0"),
        full.replace("\"test_count\":1", "\"test_count\":2"),
        full.lines().take(3).collect(),
        format!("{full}!"),
    ] {
        if accepts(&bad) {
            return Err(format!("accepted incomplete evidence: {bad}"));
        }
    }
    Ok(())
}
