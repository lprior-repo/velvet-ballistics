use super::dot::{escape_dot_label, generate_dot};

#[test]
fn dot_escapes_backslashes_and_quotes_in_labels() {
    assert_eq!(escape_dot_label(r#"quote \ slash"#), r#"quote \\ slash"#);
    assert_eq!(escape_dot_label(r#"quote \" slash"#), r#"quote \\\" slash"#);
}

#[test]
fn dot_generates_a_graph_for_a_compiled_workflow() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"version: velvet-ballistics/v1
name: dot_graph
when: {manual: {}}
steps:
  - id: complete_step
    finish: {result: 0}
"#;
    let workflow = vb_compile::compile_workflow(source).map_err(|errors| format!("{errors:?}"))?;
    let graph = generate_dot(&workflow);
    assert!(graph.dot.contains("digraph workflow"));
    assert!(graph.dot.contains("node_0"));
    Ok(())
}
