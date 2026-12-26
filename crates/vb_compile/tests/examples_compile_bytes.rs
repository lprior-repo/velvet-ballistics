#![forbid(unsafe_code)]

// Compiles every shipped example and, when VB_EXAMPLE_DUMP_DIR is set, writes the compiled parts
// to that directory so two builds can be compared byte for byte.
#[test]
fn shipped_examples_compile_and_dump_their_parts() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let Ok(entries) = std::fs::read_dir(root) else {
        panic!("examples directory must exist");
    };
    let mut compiled = 0_usize;
    for entry in entries {
        let Ok(entry) = entry else {
            panic!("examples directory entry must be readable");
        };
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("yaml") {
            continue;
        }
        let Ok(source) = std::fs::read(&path) else {
            panic!("example must be readable");
        };
        let Ok(workflow) = vb_compile::compile_workflow(&source) else {
            panic!("example {} must compile", path.display());
        };
        compiled += 1;
        if let Ok(dir) = std::env::var("VB_EXAMPLE_DUMP_DIR") {
            let name = path.file_name().unwrap_or_default();
            let target = std::path::Path::new(&dir).join(name);
            let _ = std::fs::write(target, format!("{:?}", workflow.to_parts()));
        }
    }
    assert!(compiled > 0, "at least one example must compile");
}
