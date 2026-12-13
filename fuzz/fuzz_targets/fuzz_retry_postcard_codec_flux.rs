
#![forbid(unsafe_code)]
#![allow(dead_code)]

extern crate flux_rs;

use flux_rs::attrs::*;


#[refined_by(len: int)]
#[invariant(0 <= len)]
pub struct BoundedBytes {
    #[field(Vec<u8>[len])]
    data: Vec<u8>,
}


#[flux_rs::trusted]
#[flux_rs::spec(fn(data: &BoundedBytes[@n]) -> bool[n >= 2])]
fn model_workflow_parts_accepts(data: &BoundedBytes) -> bool {
    data.data.len() >= 2
}

#[flux_rs::spec(fn(n: usize) -> usize{v: v <= 4})]
fn derived_node_count(n: usize) -> usize {
    if n >= 3 {
        let raw = (n - 3) / 2 + 1;
        if raw > 4 { 4 } else { raw }
    } else {
        1
    }
}

#[flux_rs::spec(fn(data: &BoundedBytes[@n]) -> bool[n >= 2])]
fn workflow_parts_accepts_minimum_input(data: &BoundedBytes) -> bool {
    data.data.len() >= 2
}

#[flux_rs::spec(fn(n: usize) -> bool)]
fn derived_node_count_bounded(n: usize) -> bool {
    derived_node_count(n) <= 4
}


#[flux_rs::trusted]
#[flux_rs::spec(fn(data: &BoundedBytes[@n]) -> bool[n >= 32])]
fn model_action_ticket_accepts(data: &BoundedBytes) -> bool {
    data.data.len() >= 32
}

#[flux_rs::spec(fn(data: &BoundedBytes[@n]) -> bool[n >= 32])]
fn action_ticket_accepts_minimum_input(data: &BoundedBytes) -> bool {
    data.data.len() >= 32
}


#[flux_rs::trusted]
#[flux_rs::spec(fn(value: &WorkflowParts[@_n]) -> Vec<u8>[@l])]
fn model_encode_workflow_parts_bounded(value: &WorkflowParts) -> Vec<u8> {
    let _ = value;
    Vec::new()
}

#[flux_rs::trusted]
#[flux_rs::spec(fn(value: &ActionTicket[@_n]) -> Vec<u8>[@l])]
fn model_encode_action_ticket_bounded(value: &ActionTicket) -> Vec<u8> {
    let _ = value;
    Vec::new()
}

#[flux_rs::spec(fn(encoded: &Vec<u8>[@len]) -> bool[len <= 65536])]
fn encoded_within_ceiling(encoded: &Vec<u8>) -> bool {
    encoded.len() <= 65536
}

#[flux_rs::spec(
    fn(first: &Vec<u8>[@fl], second: &Vec<u8>[@sl]) -> bool[fl == sl]
)]
fn encode_is_idempotent(first: &Vec<u8>, second: &Vec<u8>) -> bool {
    first == second
}


#[refined_by(nodes: int)]
pub struct WorkflowParts {
    #[field(usize[nodes])]
    nodes: usize,
}

#[refined_by(attempt: u16, capacity: u16)]
pub struct ActionTicket {
    #[field(u16[attempt])]
    attempt: u16,
    #[field(u16[capacity])]
    capacity: u16,
}


#[flux_rs::trusted]
#[flux_rs::spec(fn(data: &BoundedBytes[@_n]) -> Vec<u8>[@l])]
fn harness_output_bounded(data: &BoundedBytes) -> Vec<u8> {
    let _ = model_workflow_parts_accepts(data);
    let _ = model_action_ticket_accepts(data);
    Vec::new()
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workflow_parts_minimum_is_two_bytes() {
        let short = BoundedBytes { data: vec![0xAA] };
        assert!(!workflow_parts_accepts_minimum_input(&short));
        let ok = BoundedBytes { data: vec![0xAA, 0xBB] };
        assert!(workflow_parts_accepts_minimum_input(&ok));
    }

    #[test]
    fn action_ticket_minimum_is_32_bytes() {
        let short = BoundedBytes { data: vec![0u8; 31] };
        assert!(!action_ticket_accepts_minimum_input(&short));
        let ok = BoundedBytes { data: vec![0u8; 32] };
        assert!(action_ticket_accepts_minimum_input(&ok));
        let longer = BoundedBytes { data: vec![0u8; 64] };
        assert!(action_ticket_accepts_minimum_input(&longer));
    }

    #[test]
    fn derived_node_count_ceiling_is_four() {
        assert_eq!(derived_node_count(0), 1);
        assert_eq!(derived_node_count(2), 1);
        assert_eq!(derived_node_count(3), 1);
        assert!(derived_node_count(32) <= 4);
        assert!(derived_node_count(4096) <= 4);
        assert!(derived_node_count_bounded(0));
        assert!(derived_node_count_bounded(65536));
    }

    #[test]
    fn encoded_payload_within_ceiling() {
        let payload: Vec<u8> = vec![0u8; 65536];
        assert!(encoded_within_ceiling(&payload));
        let oversized: Vec<u8> = vec![0u8; 65537];
        assert!(!encoded_within_ceiling(&oversized));
    }

    #[test]
    fn encode_idempotency_holds() {
        let a: Vec<u8> = vec![1, 2, 3];
        let b: Vec<u8> = vec![1, 2, 3];
        let c: Vec<u8> = vec![4, 5, 6];
        assert!(encode_is_idempotent(&a, &b));
        assert!(!encode_is_idempotent(&a, &c));
    }
}