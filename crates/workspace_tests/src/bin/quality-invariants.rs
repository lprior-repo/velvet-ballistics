use std::process::ExitCode;

#[path = "../quality_invariants/mod.rs"]
mod quality_invariants;

fn main() -> ExitCode {
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    quality_invariants::run(&args)
}
