#[path = "../src/ipc_query.rs"]
mod ipc_query;

#[test]
fn framed_queries_preserve_loss_and_cursor() {
    for seed in [
        include_bytes!("../seeds/ipc_query/no-loss").as_slice(),
        include_bytes!("../seeds/ipc_query/overflow").as_slice(),
        include_bytes!("../seeds/ipc_query/past-end").as_slice(),
        include_bytes!("../seeds/ipc_query/inclusive").as_slice(),
        include_bytes!("../seeds/ipc_query/applied").as_slice(),
        include_bytes!("../seeds/ipc_query/dropped").as_slice(),
    ] {
        ipc_query::fuzz_ipc_query(seed);
    }
}
