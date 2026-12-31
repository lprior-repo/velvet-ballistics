#![forbid(unsafe_code)]

//! `vb_runtime` cannot depend on the compiler, so its checkpoint test reads plans that
//! were compiled here. This test keeps them equal to their sources.
//! `VB_WRITE_FIXTURES=1` writes them again.

use std::path::Path;
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn hex(bytes: &[u8]) -> String {
    let digits: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && index % 120 == 0 {
            text.push('\n');
        }
        text.push(digit);
    }
    text.push('\n');
    text
}

#[test]
fn checkpoint_plans_are_what_their_sources_compile_to() -> TestResult {
    let write = std::env::var_os("VB_WRITE_FIXTURES").is_some();
    let directory =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../vb_runtime/tests/fixtures/checkpoint");
    let mut plans = 0;
    for entry in std::fs::read_dir(directory)? {
        let source = entry?.path();
        if source.extension().is_none_or(|kind| kind != "yaml") {
            continue;
        }
        let plan = vb_compile::compile_workflow(&std::fs::read(&source)?)
            .map_err(|errors| format!("{}: {errors:?}", source.display()))?;
        let compiled = hex(&postcard::to_allocvec(&plan.to_parts())?);
        let stored = source.with_extension("hex");
        if write {
            std::fs::write(&stored, &compiled)?;
        }
        ensure!(
            std::fs::read_to_string(&stored)? == compiled,
            "{} is stale: run this test with VB_WRITE_FIXTURES=1",
            stored.display()
        )?;
        plans += 1;
    }
    try_assert_eq!(plans, 11)?;
    Ok(())
}
