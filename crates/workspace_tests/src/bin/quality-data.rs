//! `quality-data`: contract-backed AI context, required-test plan, plan
//! traceability, and evidence checks. Emits YAML on stdout; exit 0 on pass,
//! 1 on a gate failure, 2 on usage errors.
//!
//! Subcommands (argv[1]):
//! - `ai-context --crate <pkg> --topic <text>`
//! - `test-plan (--phase <n> | --missing)`
//! - `ai-plan --bead <id>`
//! - `ai-evidence --bead <id>`
//!
//! Standard flags: `--root <dir>` (default `.`), `--emit yaml`.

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
