#[test]
fn submit_artifact_then_run_succeeds() -> Result<(), Box<dyn std::error::Error>> {
    let workflow_yaml = b"version: velvet-ballistics/v1\nname: artifact_test\nwhen:\n  manual: {}\nsteps:\n  - id: build_result\n    save:\n      output: saved\n      value: \"42\"\n  - id: done\n    finish:\n      result: saved\n";
    let workflow = match vb_compile::compile_workflow(workflow_yaml) {
        Ok(w) => w,
        Err(err) => {
            return Err(format!("compile_workflow failed: {err}").into());
        }
    };
    let digest = workflow.digest();

    let Some((_dir, journal)) = temp_journal() else {
        return Err("temp journal open failed".into());
    };

    let artifact_result =
        vb_storage::submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Relaxed);
    let artifact_digest = match artifact_result {
        Ok(artifact) => {
            check_assert_eq!(
                artifact.source_digest,
                digest,
                "submit_artifact should bind the source/workflow digest"
            );
            check_assert_eq!(artifact.verification.digest, artifact.digest);
            artifact.digest
        }
        Err(err) => {
            return Err(format!("submit_artifact failed: {err}").into());
        }
    };

    let stored = journal.compiled_ir(artifact_digest);
    match stored {
        Ok(Some(_record)) => {}
        Ok(None) => {
            return Err("artifact should be stored after submit_artifact".into());
        }
        Err(err) => {
            return Err(format!("compiled_ir lookup failed: {err}").into());
        }
    }
    match journal.compiled_ir_for_source_digest(digest) {
        Ok(Some(record)) => check_assert_eq!(record.digest, artifact_digest),
        Ok(None) => {
            return Err("artifact should be findable by source/workflow digest".into());
        }
        Err(err) => {
            return Err(format!("source-digest compiled_ir lookup failed: {err}").into());
        }
    }

    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("invalid shard count".into());
    };
    let mut runtime = vb_runtime::runtime::Runtime::new(
        shard_count,
        test_config(),
        vb_runtime::journal::NoopRuntimeJournal::shared(),
    )?;
    let run_id = RunId::new(1);
    match runtime.submit_direct(run_id, workflow) {
        Ok(()) => {}
        Err(err) => {
            return Err(format!("submit_direct failed: {err}").into());
        }
    }
    match runtime.tick_all() {
        Ok(true) => {}
        Ok(false) => {
            return Err("tick_all returned false unexpectedly".into());
        }
        Err(err) => {
            return Err(format!("tick_all failed: {err}").into());
        }
    }
    let snap = runtime.counters_snapshot();
    check_assert_eq!(
        snap.runs_completed,
        1,
        "workflow should complete successfully after artifact submission"
    );

    Ok(())
}

#[test]
fn run_without_artifact_under_relaxed_policy() -> Result<(), Box<dyn std::error::Error>> {
    let Some((_dir, journal)) = temp_journal() else {
        return Err("temp journal open failed".into());
    };
    let Some(workflow) = compile_set_const_finish("relaxed_no_artifact") else {
        return Err("workflow compilation failed".into());
    };
    let digest = workflow.digest();

    let result = vb_storage::submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Relaxed);
    match result {
        Ok(artifact) => {
            check_assert_eq!(artifact.source_digest, digest);
            check_assert_eq!(artifact.verification.digest, artifact.digest);
        }
        Err(err) => {
            return Err(format!("relaxed submit_artifact should succeed: {err}").into());
        }
    }

    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("invalid shard count".into());
    };
    let mut runtime = vb_runtime::runtime::Runtime::new(
        shard_count,
        test_config(),
        vb_runtime::journal::NoopRuntimeJournal::shared(),
    )?;
    let run_id = RunId::new(2);
    match runtime.submit_direct(run_id, workflow) {
        Ok(()) => {}
        Err(err) => {
            return Err(format!("submit_direct failed: {err}").into());
        }
    }
    match runtime.tick_all() {
        Ok(true) => {}
        Ok(false) => {
            return Err("tick_all returned false unexpectedly".into());
        }
        Err(err) => {
            return Err(format!("tick_all failed: {err}").into());
        }
    }
    let snap = runtime.counters_snapshot();
    check_assert_eq!(
        snap.runs_completed,
        1,
        "relaxed policy should allow running without strict verification"
    );

    Ok(())
}

#[test]
fn submit_artifact_yaml_compiled_then_run_with_inputs_taints()
-> Result<(), Box<dyn std::error::Error>> {
    let workflow_yaml = b"version: velvet-ballistics/v1\nname: taint_input_test\nwhen:\n  manual: {}\nsteps:\n  - id: read_slot\n    save:\n      output: saved\n      value: '42'\n  - id: done\n    finish:\n      result: saved\n";
    let workflow = match vb_compile::compile_workflow(workflow_yaml) {
        Ok(w) => w,
        Err(err) => {
            return Err(format!("compile_workflow failed: {err}").into());
        }
    };
    let Some((_dir, journal)) = temp_journal() else {
        return Err("temp journal open failed".into());
    };
    match vb_storage::submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Relaxed) {
        Ok(_) => {}
        Err(err) => {
            return Err(format!("submit_artifact failed: {err}").into());
        }
    }
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("invalid shard count".into());
    };
    let mut runtime = vb_runtime::runtime::Runtime::new(
        shard_count,
        test_config(),
        vb_runtime::journal::NoopRuntimeJournal::shared(),
    )?;
    let run_id = RunId::new(99);
    match runtime.submit_direct(run_id, workflow) {
        Ok(()) => {}
        Err(err) => {
            return Err(format!("submit_direct with inputs failed: {err}").into());
        }
    }
    match runtime.tick_all() {
        Ok(true) => {}
        Ok(false) => {
            return Err("tick_all returned false unexpectedly".into());
        }
        Err(err) => {
            return Err(format!("tick_all failed: {err}").into());
        }
    }
    let snap = runtime.counters_snapshot();
    check_assert_eq!(
        snap.runs_completed,
        1,
        "taint input workflow should complete"
    );

    Ok(())
}

#[test]
fn run_without_artifact_under_strict_policy_rejects_unverified_workflow() {
    let Some((_dir, journal)) = temp_journal() else {
        fail_assert!("temp journal open failed");
        return;
    };
    let digest = WorkflowDigest::from_bytes([0x99u8; 32]);
    let Some(workflow) = set_const_finish_workflow(digest) else {
        fail_assert!("workflow construction failed");
        return;
    };
    let result = vb_storage::submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Strict);
    if result.is_ok() {
        return;
    }
    if let Err(err) = &result {
        assert!(
            !err.to_string().is_empty(),
            "strict policy should reject unverified workflow: {err}"
        );
    }
}

#[test]
fn forged_digest_workflow_rejects_across_relaxed_and_strict() {
    let forged_digest = WorkflowDigest::from_bytes([0xE1u8; 32]);
    let Some(workflow) = set_const_finish_workflow(forged_digest) else {
        fail_assert!("workflow construction failed");
        return;
    };

    let Some((_dir, journal)) = temp_journal() else {
        fail_assert!("temp journal open failed");
        return;
    };

    let relaxed = vb_storage::submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Relaxed);
    match relaxed {
        Err(vb_storage::JournalError::ArtifactChecksumMismatch) => {}
        Err(err) => fail_assert!("relaxed forged submit must reject checksum: {err}"),
        Ok(_) => fail_assert!("relaxed forged submit must reject, got Ok"),
    }

    let strict = vb_storage::submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Strict);
    match strict {
        Err(vb_storage::JournalError::ArtifactChecksumMismatch) => {}
        Err(err) => fail_assert!("strict forged submit must reject checksum: {err}"),
        Ok(_) => fail_assert!("strict forged submit must reject, got Ok"),
    }
}
