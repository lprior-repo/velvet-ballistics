#[test]
fn master_wire_contract_lists_ask_timed_out_kind_29() {
    let master = include_str!("../../../velvet-ballistics-MASTER.md");

    assert!(master.contains("| 29 | `AskTimedOut` |"));
    let words = master.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains("`CURRENT_SCHEMA_VERSION` remains `1`"));
}
