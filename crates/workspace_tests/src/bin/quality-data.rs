#[path = "../quality_data/mod.rs"]
mod quality_data;

use std::io::{self, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let (code, document) = quality_data::run(std::env::args_os().skip(1).collect());
    let mut out = io::stdout().lock();
    if serde_yaml::to_writer(&mut out, &document).is_err() || out.flush().is_err() {
        return ExitCode::from(1);
    }
    ExitCode::from(code)
}
