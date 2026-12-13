#![forbid(unsafe_code)]
#[path = "../quality_perf/mod.rs"]
mod quality_perf;
fn main() -> std::process::ExitCode {
    quality_perf::run_cli()
}
