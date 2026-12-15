use crate::quality_perf::error::{Result, bail};
use crate::quality_perf::git::validate_commit_format;

const VALID: &str = "0123456789abcdef0123456789abcdef01234567";

#[test]
fn validate_commit_format_accepts_full_lowercase_hex() -> crate::quality_perf::error::Result<()> {
    match validate_commit_format(VALID, "test") {
        Ok(value) => velvet_ballistics_workspace_tests::try_assert_eq!(value, VALID)?,
        Err(error) => bail!("expected valid commit accepted: {error}"),
    }
    Ok(())
}

#[test]
fn validate_commit_format_rejects_short_hash() -> Result<()> {
    if validate_commit_format("abc123", "test").is_ok() {
        bail!("expected short hash rejected");
    }
    Ok(())
}

#[test]
fn validate_commit_format_rejects_uppercase_hex() -> Result<()> {
    let commit = "0123456789ABCDEF0123456789abcdef01234567";
    if validate_commit_format(commit, "test").is_ok() {
        bail!("expected uppercase hash rejected");
    }
    Ok(())
}

#[test]
fn validate_commit_format_rejects_non_hex_character() -> Result<()> {
    let commit = "z123456789abcdef0123456789abcdef01234567";
    if validate_commit_format(commit, "test").is_ok() {
        bail!("expected non-hex hash rejected");
    }
    Ok(())
}

#[test]
fn validate_commit_format_rejects_wrong_length() -> Result<()> {
    let commit = "0123456789abcdef0123456789abcdef012345678";
    if validate_commit_format(commit, "test").is_ok() {
        bail!("expected 41-char hash rejected");
    }
    Ok(())
}
