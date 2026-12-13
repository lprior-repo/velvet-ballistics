#![forbid(unsafe_code)]

#[path = "../quality_alloc/mod.rs"]
mod quality_alloc;

fn main() -> std::process::ExitCode {
    quality_alloc::main_exit()
}
