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
    check_condition!(graph.dot.contains("digraph workflow"));
    check_condition!(graph.dot.contains("node_0"));
    Ok(())
}

#[test]
fn dot_terminates_compiled_label_after_backslash() -> Result<(), Box<dyn std::error::Error>> {
    // Source IDs are restricted to ASCII identifiers. Exercise the compiled name table.
    let source = br#"version: velvet-ballistics/v1
name: dot_graph
when: {manual: {}}
steps:
  - id: complete_step
    finish: {result: 0}
"#;
    let mut parts = vb_compile::compile_workflow(source)
        .map_err(|errors| format!("{errors:?}"))?
        .to_parts();
    let (index, name) = parts
        .step_names
        .iter_mut()
        .enumerate()
        .find(|(_, name)| name.as_ref() == "complete_step")
        .ok_or("missing finish name")?;
    *name = Box::from(r#"終"端\"#);
    let workflow = vb_core::CompiledWorkflow::try_from_parts(parts)?;
    let graph = generate_dot(&workflow);
    let expected = format!(r#"    node_{index} [label="{index}: 終\"端\\"];"#);
    check_condition!(
        graph.dot.lines().any(|line| line == expected),
        "{}",
        graph.dot
    );
    Ok(())
}

proptest::proptest! {
    #[test]
    fn dot_unicode_labels_escape_each_delimiter_once(
        chars in proptest::collection::vec(proptest::arbitrary::any::<char>(), 0..65),
        run in 1usize..9,
    ) {
        let label = format!("{}\\\"{}", chars.into_iter().collect::<String>(), "\\".repeat(run));
        let escaped = escape_dot_label(&label);
        let mut encoded = escaped.chars();
        for ch in label.chars() {
            if matches!(ch, '\\' | '"') {
                proptest::prop_assert_eq!(encoded.next(), Some('\\'));
            }
            proptest::prop_assert_eq!(encoded.next(), Some(ch));
        }
        proptest::prop_assert_eq!(encoded.next(), None);
    }
}
