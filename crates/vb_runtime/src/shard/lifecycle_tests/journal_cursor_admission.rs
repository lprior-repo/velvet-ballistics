/// The two rows of an admission and the inputs that go with them.
fn admission(run: RunId) -> Check<([RuntimeJournalEvent; 2], RunInputsRecord)> {
    let workflow = wait_workflow().ok_or("workflow")?;
    let admission = crate::admission::RunAdmission::with_budget(
        workflow.digest(),
        run,
        CapabilitySet::empty(),
        vb_core::RuntimePolicy::Strict,
        journal_bytes_budget(u64::MAX),
    );
    let artifact = admission.artifact_digest();
    let inputs = RunInputsRecord::new(run, artifact, workflow.digest(), &workflow, Box::default())?;
    let admission = admission
        .with_input_digest(RunInputBinding::Digest(inputs.input_digest()))
        .with_policy_pin(RunPolicyPin::Pinned(artifact));
    let submitted = RuntimeJournalEvent::RunSubmitted {
        run,
        workflow: workflow.digest(),
    };
    Ok((
        [submitted, RuntimeJournalEvent::RunAdmission { admission }],
        inputs,
    ))
}

/// JournalCursor's VIEW Seen merges `admit` and `two`: both write two
/// first-attempt rows without charging the run. TLC expands only `two`.
/// Replay its suffixes after the real admission, keeping the distinct row
/// contents visible to the memory snapshot checks throughout the suffix.
fn memory_after_admission(rows: &str) -> Check<String> {
    let observation = |prefix: &str| rows.lines().find_map(|line| line.strip_prefix(prefix));
    let initial = observation("memory|").ok_or("missing memory start")?;
    let admitted = observation("memory,admit|").ok_or("missing volatile admission")?;
    check_assert_eq!(observation("memory,two|"), Some(admitted));
    let mut paths = format!("memory|{initial}\nmemory,admit|{admitted}\n");
    for suffix in rows
        .lines()
        .filter_map(|line| line.strip_prefix("memory,two,"))
    {
        paths.push_str("memory,admit,");
        paths.push_str(suffix);
        paths.push('\n');
    }
    Ok(paths)
}
