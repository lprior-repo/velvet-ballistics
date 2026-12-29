#![forbid(unsafe_code)]

#[macro_use]
#[path = "common/checks.rs"]
mod checks;

// The duplicate-key walk runs on the error path of `parse_ast` after the profile check has
// already failed. It must refuse deep input with an error instead of overflowing the stack.
#[test]
fn deep_sequence_after_a_directive_is_refused_without_overflowing_the_stack() {
    let mut text = String::from("%YAML 1.2\n---\n");
    for _ in 0..400_000 {
        text.push_str("- ");
    }
    text.push_str("x\n");
    let compiler = vb_compile::YamlCompiler::default();
    let result = compiler.parse_ast(text.as_bytes());
    assert!(result.is_err(), "deep input must be refused");
}

#[test]
fn duplicate_key_nested_under_a_sequence_is_still_refused() -> Result<(), Box<dyn std::error::Error>>
{
    let text = "version: velvet-ballistics/v1\nname: dup\nwhen: {manual: {}}\nsteps:\n  - id: a\n    set: {output: x, value: '1'}\n    set: {output: y, value: '2'}\n";
    let compiler = vb_compile::YamlCompiler::default();
    let Err(errors) = compiler.parse_ast(text.as_bytes()) else {
        return Err("a repeated key must be refused".into());
    };
    check_condition!(
        matches!(
            errors.0.first(),
            Some(vb_compile::CompileError::DuplicateKey { .. })
        ),
        "a repeated key must be refused as DuplicateKey"
    );
    Ok(())
}
