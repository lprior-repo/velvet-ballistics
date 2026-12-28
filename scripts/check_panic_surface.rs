mod check_panic_surface_cases;
mod check_test_ownership;
mod gate_fixture;
mod production_graph;

use std::path::Path;

/// `file:line:name` for every panicking macro and call that a shipped build contains.
fn violations(graph: &production_graph::Graph) -> Vec<String> {
    let mut out = Vec::new();
    for (path, source) in &graph.production {
        for (offset, name) in check_test_ownership::panic_hits(&source.text) {
            if !source.is_test(offset) {
                out.push(format!("{path}:{}:{name}", source.line(offset)));
            }
        }
    }
    out
}

fn scan(root: &Path) -> Result<Vec<String>, String> {
    production_graph::load(root).map(|graph| violations(&graph))
}

fn main() -> Result<(), String> {
    if !check_test_ownership::self_test() || !check_panic_surface_cases::run() {
        return Err("self-test failed".to_owned());
    }
    println!("PanicSurfaceSelfTest: PASS");
    let graph = production_graph::load(Path::new("."))?;
    let found = violations(&graph);
    found.iter().for_each(|violation| println!("{violation}"));
    println!(
        "ScanSummary|files={}|production={}|violations={}",
        graph.files,
        graph.production.len(),
        found.len()
    );
    if found.is_empty() {
        println!("NoViolationFound\nExitCode: 0");
        return Ok(());
    }
    eprintln!("ViolationFound: production panic/assert macro surface is non-empty\nExitCode: 2");
    std::process::exit(2);
}
