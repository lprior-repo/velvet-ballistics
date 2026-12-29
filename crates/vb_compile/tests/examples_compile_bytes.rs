#![forbid(unsafe_code)]

#[macro_use]
#[path = "common/checks.rs"]
mod checks;

// Compiles every shipped example and, when VB_EXAMPLE_DUMP_DIR is set, writes the compiled parts
// to that directory so two builds can be compared byte for byte.
#[test]
fn shipped_examples_compile_and_dump_their_parts() -> Result<(), Box<dyn std::error::Error>> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let entries = std::fs::read_dir(root)?;
    let mut compiled = 0_usize;
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("yaml") {
            continue;
        }
        let source = std::fs::read(&path)?;
        let workflow = vb_compile::compile_workflow(&source)
            .map_err(|err| format!("example {} must compile: {err:?}", path.display()))?;
        compiled += 1;
        if let Ok(dir) = std::env::var("VB_EXAMPLE_DUMP_DIR") {
            let name = path.file_name().unwrap_or_default();
            let target = std::path::Path::new(&dir).join(name);
            std::fs::write(target, format!("{:?}", workflow.to_parts()))?;
        }
    }
    check_condition!(compiled > 0, "at least one example must compile");
    Ok(())
}
