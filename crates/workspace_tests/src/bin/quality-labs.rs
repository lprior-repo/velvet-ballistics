use std::io::{self, Write};
use std::process::ExitCode;

#[path = "../quality_labs/mod.rs"]
mod quality_labs;

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    match std::env::current_dir() {
        Ok(root) => ExitCode::from(quality_labs::run(&root, &argv, &mut io::stdout().lock())),
        Err(error) => {
            match writeln!(io::stderr().lock(), "{error}") {
                Ok(()) | Err(_) => {}
            }
            ExitCode::from(1)
        }
    }
}
