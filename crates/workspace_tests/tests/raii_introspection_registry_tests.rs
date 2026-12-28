#![forbid(unsafe_code)]

use vb_core::ids::RunId;
use vb_runtime::shard::{InspectResponse, InspectSnapshotFormatter};
use velvet_ballistics_workspace_tests::ensure;

#[test]
fn inspect_snapshot_formatting_stays_cold_path() -> Result<(), String> {
    let response = InspectResponse::NotFound {
        run: RunId::new(1030),
        correlation: 42,
    };

    let formatted = InspectSnapshotFormatter::format_snapshot(&response);

    ensure!(
        formatted.contains("NotFound"),
        "formatted output should contain NotFound"
    )?;
    ensure!(
        formatted.contains("1030"),
        "formatted output should contain run id"
    )?;

    Ok(())
}
