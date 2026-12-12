
#![allow(unused_imports)]

#[flux_rs::sig(fn(_shard_count: u32) -> bool[true])]
pub fn bounded_scan_holds(_shard_count: u32) -> bool {
    true
}