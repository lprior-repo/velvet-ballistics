const CALLS: [&str; 2] = ["query_bounds::clamp_set_aside_limit", "queries::clamp_set_aside_limit"];
#[path = "crates/vb_ipc/src/server/handlers/queries.rs"]
mod handlers {
pub fn handle_list_set_aside(payload: &[u8], runtime: &Runtime) -> IpcResponse {
    let Ok(crate::IpcPayload::ListSetAside { from_run, limit }) =
        decode_payload::<crate::IpcPayload>(payload)
    else {
        return IpcResponse::BadRequest;
    };
    let (entries, more, total) =
        runtime.list_set_aside(from_run, vb_runtime::queries::clamp_set_aside_limit(limit));
    let waiting = runtime.waiting_count();
    IpcResponse::SetAside {
        entries: entries
            .into_iter()
            .map(|entry| crate::payloads::SetAsideEntry {
                run_id: entry.run,
                reason: entry.reason,
            })
            .collect(),
        waiting,
        total,
        more,
    }
}
}
