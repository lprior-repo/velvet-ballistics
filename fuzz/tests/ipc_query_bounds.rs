#[path = "../src/ipc_query_bounds.rs"]
mod ipc_query_bounds;

#[test]
fn a_valid_framed_reply_can_exceed_one_kib() -> Result<(), Box<dyn std::error::Error>> {
    use vb_ipc::{IpcCommand, SetAsideEntry, server::IpcResponse};
    let entries = (1..=64)
        .map(|id| SetAsideEntry {
            run_id: vb_core::RunId::new(id),
            reason: "waiting for capacity".into(),
        })
        .collect();
    let reply = IpcResponse::SetAside {
        entries,
        waiting: 64,
        total: 64,
        more: false,
    };
    let body = postcard::to_allocvec(&reply)?;
    let frame = vb_ipc::encode_frame(IpcCommand::ListSetAside, 0, 42, &body)?;
    assert!(frame.len() > 1024);
    assert!(frame.len() < vb_ipc::MaxPayloadBytes::DEFAULT.get());
    assert_eq!(
        ipc_query_bounds::check_limits(&frame)?.bytes().as_ref(),
        frame
    );
    Ok(())
}

#[test]
fn exact_limits_and_first_excess_are_checked() {
    let max = vb_ipc::MaxPayloadBytes::DEFAULT.get();
    for size in [1024, 1025, max, max.saturating_add(1)] {
        let result = ipc_query_bounds::check_limits(&vec![0; size]);
        assert_eq!(result.is_ok(), size <= max);
    }
}
