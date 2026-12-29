#[path = "crates/vb_ipc/src/server/handlers/queries.rs"]
mod handlers {
pub fn page_limit(limit: u32) -> u32 {
    vb_runtime::queries::clamp_set_aside_limit(limit)
}
}
