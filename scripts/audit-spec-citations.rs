
const REGISTRY_PREFIX: &str = "/.cargo/registry/src/";

const STOP: &[&str] = &[
    "types",
    "rs",
    "crates",
    "vb_runtime",
    "vb_core",
    "vb_storage",
    "vb_ipc",
    "src",
    "shard",
    "production",
    "production_inner",
    "mirror",
    "variant",
    "field",
    "struct",
    "enum",
    "fn",
    "pub",
    "const",
    "the",
    "at",
    "is",
    "in",
    "of",
    "and",
    "per",
    "line",
    "lines",
    "range",
    "run",
    "admission",
    "parts",
    "ipc",
    "runtime",
    "transitions",
    "verus",
    "verification",
    "extern",
    "spec",
    "proof",
    "model",
    "file",
    "see",
    "for",
    "with",
    "from",
    "this",
    "that",
    "into",
    "over",
    "under",
    "when",
    "where",
    "which",
    "also",
];

#[path = "audit_spec_citations/driver.rs"]
mod audit_spec_citations_driver;

fn main() {
    let args = std::env::args_os()
        .skip(1)
        .map(|argument| argument.into_string())
        .collect::<Result<Vec<_>, _>>();
    let exit_code = match args {
        Ok(args) => audit_spec_citations_driver::run(&args),
        Err(_) => write_error("arguments must be valid UTF-8", 64),
    };
    std::process::exit(exit_code);
}

fn write_error(message: &str, fallback: i32) -> i32 {
    use std::io::Write;
    match writeln!(std::io::stderr().lock(), "{message}") {
        Ok(()) => fallback,
        Err(_) => 3,
    }
}
