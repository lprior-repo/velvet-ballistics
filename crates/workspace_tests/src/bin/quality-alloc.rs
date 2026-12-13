#![forbid(unsafe_code)]
//! Hot-path allocation gate CLI: `quality-alloc alloc-check --suite hotpath`.
//!
//! Exit codes: 0 pass, 1 gate failure or runtime error, 2 usage error.

#[path = "../quality_alloc/mod.rs"]
mod quality_alloc;

fn main() -> std::process::ExitCode {
    quality_alloc::main_exit()
}
