use super::{Passed, WORKSPACE, root, run_group};
use crate::control_binding;
use std::{io::Write, path::Path};
use velvet_ballistics_workspace_tests::replay_exact;

pub(crate) fn inventory() -> Result<(), String> {
    control_binding::check(root())?;
    let replays = control_binding::engine::REPLAYS;
    let log = run_group("vb_runtime", &["--lib"], replays, &[])?;
    let mut passed = Passed::default();
    passed.record(&log);
    for name in replays {
        passed.require_exact(name)?;
    }
    write!(std::io::stdout().lock(), "{log}").map_err(|e| e.to_string())?;
    for (package, target, name) in [
        (
            "vb_core",
            "--lib",
            "engine::signals::tests::drive_budget_replays_tlc_consumption",
        ),
        (
            "vb_core",
            "--lib",
            "frame::slot_model::frame_slots_replay_tlc_edges",
        ),
        (
            "vb_core",
            "--lib",
            "frame::reuse_model::frame_reuse_replays_tlc_edges",
        ),
        (
            "vb_ipc",
            "--lib",
            "ingress::model::memory_ingress_replays_tlc_edges",
        ),
        (
            "vb_core",
            "--lib",
            "frame::tests_and_verification::tests::frame_accounting_replays_tlc_edges",
        ),
        (
            "vb_core",
            "--lib",
            "engine::step::tests_state::step_once_signal_maps_to_correct_state",
        ),
        (
            "vb_runtime",
            "--lib",
            "shard::lifecycle::tests::handle_ask_answer_batch_append_failures_leave_no_partial_rows",
        ),
        (
            WORKSPACE,
            "--test=dst_ingress",
            "durable::ipc_durability_replays_tlc_acknowledgements",
        ),
        (
            "vb_runtime",
            "--lib",
            "control_inventory_replays_every_tlc_state_operation",
        ),
        (
            "vb_storage",
            "--lib",
            "journal_projection_replays_all_events",
        ),
        (
            "vb_storage",
            "--lib",
            "codec::decode_model::journal_decode_replays_tlc_fault_pairs",
        ),
        (
            "vb_http",
            "--lib",
            "transport::body_model::http_body_replays_tlc_completions",
        ),
        ("vb_runtime", "--lib", "handler_rearm_replays_tlc_ownership"),
        (
            "vb_ipc",
            "--lib",
            "commands::header_model::header_model_replays_tlc_precedence",
        ),
        (
            "vb_ipc",
            "--lib",
            "server::dispatch_model::ipc_dispatch_replays_tlc_inputs",
        ),
        (
            "velvet-ballistics",
            "--test=lifecycle_integration",
            "journal_lifecycle_replays_every_tlc_row",
        ),
    ] {
        let log = run_group(package, &[target], &[name], &[])?;
        let mut passed = Passed::default();
        passed.record(&log);
        passed.require(name)?;
        write!(std::io::stdout().lock(), "{log}").map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub(crate) fn replay_network(path: &Path) -> Result<(), String> {
    replay_exact::check_bindings(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/tla/LifecycleNetwork.tla"
        )),
        replay_exact::NETWORK_ACTION_BINDINGS,
    )?;
    replay_archive(
        path,
        "--test=dst_lifecycle_network",
        "network_archive_rejects_changed_durability_and_ack_order",
        "VB_DST_NETWORK_REPLAY",
    )
}

pub(crate) fn replay_ipc(path: &Path) -> Result<(), String> {
    replay_exact::check_bindings(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/tla/IpcDurability.tla"
        )),
        replay_exact::IPC_ACTION_BINDINGS,
    )?;
    replay_archive(
        path,
        "--test=dst_ingress",
        "durable::ipc_durability_replays_tlc_acknowledgements",
        "VB_DST_IPC_REPLAY",
    )
}

fn replay_archive(path: &Path, target: &str, name: &str, key: &str) -> Result<(), String> {
    let file = path.canonicalize().map_err(|e| e.to_string())?;
    let path = file.to_str().ok_or("non-UTF8 network trace path")?;
    let log = run_group(
        WORKSPACE,
        &[target],
        &[name, "--exact"],
        &[(key, path.to_owned())],
    )?;
    let mut passed = Passed::default();
    passed.record(&log);
    passed.require_exact(name)?;
    write!(std::io::stdout().lock(), "{log}").map_err(|e| e.to_string())
}
