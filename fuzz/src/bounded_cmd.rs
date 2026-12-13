pub const SMOKE_COMMAND_TIMEOUT_SECS: u64 = 5;

pub fn run_bounded(program: &str, args: &[&str], env: &[(&str, &str)], timeout_secs: u64) {
    let timeout_arg = std::format!("{timeout_secs}s");
    let mut command = std::process::Command::new("timeout");
    command.arg(timeout_arg).arg(program).args(args);
    for (key, value) in env {
        command.env(key, value);
    }
    match command.output() {
        Ok(_) | Err(_) => {}
    }
}

pub fn run_smoke_bounded(program: &str, args: &[&str], env: &[(&str, &str)]) {
    run_bounded(program, args, env, SMOKE_COMMAND_TIMEOUT_SECS);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_command_returns_within_cap() {
        let start = std::time::Instant::now();
        run_bounded("true", &[], &[], 5);
        assert!(
            start.elapsed() < std::time::Duration::from_secs(5),
            "true must return at once"
        );
    }

    #[test]
    fn slow_command_is_killed_at_cap() {
        let start = std::time::Instant::now();
        run_bounded("sleep", &["30"], &[], 1);
        let elapsed = start.elapsed();
        assert!(
            elapsed < std::time::Duration::from_secs(10),
            "sleep 30 must die near the 1s cap, took {elapsed:?}"
        );
        assert!(
            elapsed >= std::time::Duration::from_millis(500),
            "cap must actually wait out the second, took {elapsed:?}"
        );
    }

    #[test]
    fn missing_program_does_not_panic() {
        run_bounded("definitely-not-a-real-program-xyz", &[], &[], 5);
    }
}
