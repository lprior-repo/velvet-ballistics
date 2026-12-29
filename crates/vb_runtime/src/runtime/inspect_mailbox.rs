use super::fixtures::{accept_workflow, runtime, storage, waiting_workflow};
use vb_core::RunId;

#[test]
fn inspect_mailbox_replays_tlc_edges() -> Result<(), Box<dyn std::error::Error>> {
    let (_dir, journal, queue) = storage()?;
    let mut runtime = runtime(&journal, &queue)?;
    let run = RunId::new(717);
    let workflow = waiting_workflow()?;
    accept_workflow(&journal, &workflow, &[])?;
    runtime.submit_direct(run, workflow)?;
    check_condition!(runtime.tick_all()?);
    let rows = include_str!("../../tests/fixtures/inspect_mailbox.txt");
    check_assert_eq!(rows.lines().count(), 9);
    for row in rows.lines() {
        let values = row
            .split('|')
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()?;
        let &[before, request, after, returned] = values.as_slice() else {
            return Err(row.into());
        };
        let expected = |id| (id != 0).then(|| runtime.snapshot_run(run, id)).transpose();
        let reply = expected(returned)?;
        let pending = expected(after)?;
        if before != 0 {
            runtime.shard_for_run_mut(run)?.handle_inspect(run, before);
        }
        let taken = if request == 0 {
            runtime.take_inspect_response(run)?
        } else {
            runtime.shard_for_run_mut(run)?.handle_inspect(run, request);
            None
        };
        check_assert_eq!(taken, reply, "{row}");
        check_assert_eq!(runtime.take_inspect_response(run)?, pending, "{row}");
        check_assert_eq!(runtime.take_inspect_response(run)?, None, "{row}");
    }
    Ok(())
}
