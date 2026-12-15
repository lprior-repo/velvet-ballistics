//! Prepare one mutation in a disposable workspace. A missing or ambiguous
//! match is a fixture error and cannot be counted as a killed mutant.
#![forbid(unsafe_code)]
use std::{env, fs, process::ExitCode};
fn prepare() -> Result<(), String> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let [source, output, before, after] = args.as_slice() else {
        return Err("expected SOURCE OUTPUT BEFORE AFTER".into());
    };
    let original = fs::read_to_string(source).map_err(|e| format!("{source}: {e}"))?;
    if before.is_empty() || before == after || original.matches(before).count() != 1 {
        return Err(format!(
            "Expected a single distinct mutation site for {before:?} in {source}"
        ));
    }
    fs::write(output, original.replacen(before, after, 1)).map_err(|e| format!("{output}: {e}"))
}
fn main() -> ExitCode {
    match prepare() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}
