use super::{Command, args, parse_args};
use crate::checkpoint_config::{CheckpointConfig, CheckpointMode};

fn config(extra: &[&str]) -> Result<CheckpointConfig, String> {
    let mut argv = args(&["vb", "ipc-serve", "--db", "db", "--socket", "sock"]);
    argv.extend(args(extra));
    match parse_args(&argv) {
        Ok(Command::IpcServe { checkpoint, .. }) => Ok(checkpoint),
        other => Err(format!("{other:?}")),
    }
}

#[test]
fn checkpoint_default_off_and_zero_overrides_explicit_mode() -> Result<(), String> {
    check_assert_eq!(config(&[])?, CheckpointConfig::default());
    for mode in ["shadow", "on"] {
        let off = config(&["--checkpoint-mode", mode, "--checkpoint-every-rows=0"])?;
        check_condition!(!off.enabled());
        check_assert_eq!(off.every_rows(), 0);
    }
    check_condition!(!config(&["--checkpoint-max-bytes=128"])?.enabled());
    Ok(())
}

#[test]
fn checkpoint_explicit_options_and_design_defaults() -> Result<(), String> {
    let on = config(&["--checkpoint-mode=on"])?;
    check_condition!(on.enabled());
    check_assert_eq!(on.mode(), CheckpointMode::On);
    check_assert_eq!(on.every_rows(), 4096);
    check_assert_eq!(on.max_bytes(), 1_048_576);
    let shadow = config(&["--checkpoint-every-rows", "1", "--checkpoint-max-bytes=1"])?;
    check_condition!(shadow.enabled());
    check_assert_eq!(shadow.mode(), CheckpointMode::Shadow);
    check_assert_eq!(shadow.every_rows(), 1);
    check_assert_eq!(shadow.max_bytes(), 1);
    Ok(())
}

#[test]
fn checkpoint_rejects_invalid_flags_even_when_disabled() {
    for flag in [
        "--checkpoint-mode=off",
        "--checkpoint-mode=",
        "--checkpoint-every-rows=-1",
        "--checkpoint-every-rows=18446744073709551616",
        "--checkpoint-max-bytes=0",
        "--checkpoint-max-bytes=1048577",
        "--checkpoint-max-bytes=NaN",
        "--checkpoint-mode",
    ] {
        assert!(config(&[flag]).is_err(), "accepted {flag}");
    }
    assert!(config(&["--checkpoint-mode=shadow", "--checkpoint-mode=on"]).is_err());
}

#[test]
fn checkpoint_help_and_config_match_runtime_and_storage_caps()
-> Result<(), Box<dyn std::error::Error>> {
    let usage = crate::constants::HELP
        .lines()
        .find(|line| line.split_whitespace().next() == Some("ipc-serve"))
        .ok_or("missing ipc-serve usage")?;
    for name in [
        "--checkpoint-mode",
        "--checkpoint-max-bytes",
        "--checkpoint-every-rows",
    ] {
        check_condition!(usage.contains(name));
        check_condition!(parse_args(&args(&["vb", "doctor", name, "1"])).is_err());
    }
    let cap = config(&["--checkpoint-mode=shadow", "--checkpoint-max-bytes=1048576"])?.max_bytes();
    check_assert_eq!(cap, vb_runtime::recovery::image::MAX_IMAGE_BYTES);
    check_assert_eq!(
        cap,
        usize::try_from(vb_storage::constants::MAX_CHECKPOINT_BYTES)?
    );
    Ok(())
}
