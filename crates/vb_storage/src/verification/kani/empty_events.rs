{
    let run_id = RunId::new(kani::any::<u64>());
    let result = hydrate_run_frame_from_events(&[], run_id);
    kani::assert(
        matches!(result, Err(RecoveryError::NoRecoveryData { run }) if run == run_id),
        "empty events must return NoRecoveryData for the requested run",
    );
    kani::cover!(run_id.get() == 0, "zero run");
    kani::cover!(run_id.get() == u64::MAX, "largest run");
}
