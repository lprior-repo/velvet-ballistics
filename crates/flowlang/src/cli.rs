//! Command line. Exit codes: 0 accepted, 1 refused, 2 usage, 3 unreadable input, 4 no verdict.

mod args;

use std::io::Write;

const USAGE: &str = "usage:\n  flow fmt FILE\n  flow contract CONTRACT\n  flow check FILE --contract CONTRACT\n  flow build FILE --contract CONTRACT --out ARTIFACT\n  flow verify ARTIFACT --contract CONTRACT\n  flow explain CODE\n";

/// Runs `flow` with the arguments after the program name and returns the exit code.
#[must_use]
pub fn run(args: &[String]) -> u8 {
    let mut stdout = std::io::stdout().lock();
    let mut stderr = std::io::stderr().lock();
    run_with(args, &mut stdout, &mut stderr)
}

fn run_with(args: &[String], _stdout: &mut dyn Write, stderr: &mut dyn Write) -> u8 {
    match args::parse(args) {
        Ok(_command) => {
            if writeln!(stderr, "flow: compiler phases are unavailable").is_err() {
                return 4;
            }
            4
        }
        Err(()) => {
            if write!(stderr, "{USAGE}").is_err() {
                return 4;
            }
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::run_with;

    fn strings(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn wrong_command_lines_exit_two_without_stdout() {
        for text in ["", "fmt", "check a.vl", "explain E_SIZE extra"] {
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            assert_eq!(run_with(&strings(text), &mut stdout, &mut stderr), 2);
            assert!(stdout.is_empty());
            assert!(String::from_utf8(stderr).is_ok_and(|text| text.starts_with("usage:")));
        }
    }
}
