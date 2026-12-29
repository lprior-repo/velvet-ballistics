#[macro_use]
#[path = "common/checks.rs"]
mod checks;

use vb_compile::{CompileError, CompileErrors, compile_workflow};
fn compile(root: &str, expr: &str) -> Result<vb_core::CompiledWorkflow, CompileErrors> {
    let source = format!(
        r#"version: velvet-ballistics/v1
name: probe
when: {{manual: {{}}}}
vars: {{obj: {{missing: 1}}}}
steps:
  - id: seed
    set: {{output: {root}, value: '$vars.obj'}}
  - id: work
    set: {{output: result, value: '{expr}'}}
  - id: done
    finish: {{result: '$result'}}
"#
    );
    compile_workflow(source.as_bytes())
}

#[test]
fn missing_declarations_cannot_fall_back_to_output_fields() -> Result<(), String> {
    for (root, expected) in [
        ("secrets", "secrets"),
        ("input", "declaration"),
        ("vars", "declaration"),
        ("step", "step"),
        ("steps", "step"),
    ] {
        for suffix in ["missing", "missing.child"] {
            let path = format!("${root}.{suffix}");
            let errors = compile(root, &path)
                .err()
                .ok_or_else(|| format!("resolved undeclared {path}"))?;
            let [
                CompileError::UnknownReferenceName {
                    kind, reference, ..
                },
            ] = errors.0.as_slice()
            else {
                return Err(format!("{path}: {errors:?}"));
            };
            check_assert_eq!(*kind, expected);
            check_assert_eq!(reference.as_ref(), path);
        }
    }
    Ok(())
}
#[test]
fn declared_paths_and_plain_aliases_still_resolve() -> Result<(), String> {
    for path in [
        "$data.missing",
        "$step.seed.missing",
        "$steps.seed.missing",
        "$vars.obj.missing",
        "$secrets",
    ] {
        compile(
            if path == "$secrets" {
                "secrets"
            } else {
                "data"
            },
            path,
        )
        .map_err(|e| format!("{path}: {e:?}"))?;
    }
    Ok(())
}
