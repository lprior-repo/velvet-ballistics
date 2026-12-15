#![forbid(unsafe_code)]
use vb_storage::error::JournalError;
use vb_storage::journal::parse_event;

const OLD_SHA: &str = "423d8ae8b667d82b4d36e57d29d7ef2aede08bdf";

fn load_golden(name: &str) -> Result<&'static [u8], String> {
    let bytes: &[u8] = match name {
        "small-canonical" => include_bytes!("fixtures/legacy-wire/small-canonical.bin"),
        "high-values" => include_bytes!("fixtures/legacy-wire/high-values.bin"),
        "max-attempt-capacity" => include_bytes!("fixtures/legacy-wire/max-attempt-capacity.bin"),
        _ => return Err(format!("unknown golden fixture {name}")),
    };
    if bytes.is_empty() {
        return Err(format!("golden fixture {name} is empty"));
    }
    Ok(bytes)
}

fn load_manifest() -> Result<serde_json::Value, String> {
    serde_json::from_str(include_str!("fixtures/legacy-wire/manifest.json"))
        .map_err(|error| format!("failed to parse manifest: {error}"))
}

fn verify_fixture(name: &str, bytes: &[u8], manifest: &serde_json::Value) -> Result<(), String> {
    let cases = manifest
        .get("cases")
        .and_then(|v| v.as_array())
        .ok_or("manifest missing cases array")?;

    let case = cases
        .iter()
        .find(|c| c.get("name").and_then(|v| v.as_str()) == Some(name))
        .ok_or(format!("manifest missing case {}", name))?;

    let expected_length = case
        .get("length")
        .and_then(|v| v.as_u64())
        .ok_or(format!("manifest case {} missing length", name))?;
    let actual_length = u64::try_from(bytes.len())
        .map_err(|_| format!("fixture {} length too large for u64", name))?;
    if actual_length != expected_length {
        return Err(format!(
            "fixture {} length mismatch: expected {}, got {}",
            name, expected_length, actual_length
        ));
    }

    let expected_digest = case
        .get("blake3")
        .and_then(|v| v.as_str())
        .ok_or(format!("manifest case {} missing blake3", name))?;
    let actual_digest = blake3::hash(bytes).to_hex().to_string();
    if actual_digest != expected_digest {
        return Err(format!(
            "fixture {} BLAKE3 mismatch:\n  expected: {}\n  actual:   {}",
            name, expected_digest, actual_digest
        ));
    }

    Ok(())
}

#[test]
fn legacy_small_canonical_rejected_by_current_decoder() -> Result<(), String> {
    let name = "small-canonical";
    let bytes = load_golden(name)?;
    let manifest = load_manifest()?;
    verify_fixture(name, bytes, &manifest)?;

    let result = parse_event(bytes);

    match result {
        Err(JournalError::PostcardDecodeFailed(source)) => {
            if !matches!(source, postcard::Error::DeserializeBadVarint) {
                return Err(format!(
                    "{}: wrong postcard variant: {:?} (expected DeserializeBadVarint)",
                    name, source
                ));
            }
            eprintln!(
                "[OK] {} rejected: PostcardDecodeFailed(DeserializeBadVarint)",
                name
            );
            Ok(())
        }
        Err(e) => Err(format!(
            "{}: unexpected error type: {} (expected PostcardDecodeFailed)",
            name, e
        )),
        Ok(event) => Err(format!(
            "{}: decoded successfully but should have failed: {:?}",
            name, event
        )),
    }
}

#[test]
fn legacy_high_values_rejected_by_current_decoder() -> Result<(), String> {
    let name = "high-values";
    let bytes = load_golden(name)?;
    let manifest = load_manifest()?;
    verify_fixture(name, bytes, &manifest)?;

    let result = parse_event(bytes);

    match result {
        Err(JournalError::PostcardDecodeFailed(source)) => {
            if !matches!(source, postcard::Error::DeserializeBadVarint) {
                return Err(format!(
                    "{}: wrong postcard variant: {:?} (expected DeserializeBadVarint)",
                    name, source
                ));
            }
            eprintln!(
                "[OK] {} rejected: PostcardDecodeFailed(DeserializeBadVarint)",
                name
            );
            Ok(())
        }
        Err(e) => Err(format!(
            "{}: unexpected error type: {} (expected PostcardDecodeFailed)",
            name, e
        )),
        Ok(event) => Err(format!(
            "{}: decoded successfully but should have failed: {:?}",
            name, event
        )),
    }
}

#[test]
fn legacy_max_attempt_capacity_rejected_by_current_decoder() -> Result<(), String> {
    let name = "max-attempt-capacity";
    let bytes = load_golden(name)?;
    let manifest = load_manifest()?;
    verify_fixture(name, bytes, &manifest)?;

    let result = parse_event(bytes);

    match result {
        Err(JournalError::PostcardDecodeFailed(source)) => {
            if !matches!(source, postcard::Error::DeserializeBadVarint) {
                return Err(format!(
                    "{}: wrong postcard variant: {:?} (expected DeserializeBadVarint)",
                    name, source
                ));
            }
            eprintln!(
                "[OK] {} rejected: PostcardDecodeFailed(DeserializeBadVarint)",
                name
            );
            Ok(())
        }
        Err(e) => Err(format!(
            "{}: unexpected error type: {} (expected PostcardDecodeFailed)",
            name, e
        )),
        Ok(event) => Err(format!(
            "{}: decoded successfully but should have failed: {:?}",
            name, event
        )),
    }
}

#[test]
fn legacy_golden_fixtures_have_valid_envelopes() -> Result<(), String> {
    let names = ["small-canonical", "high-values", "max-attempt-capacity"];
    let manifest = load_manifest()?;

    for name in names {
        let bytes = load_golden(name)?;
        verify_fixture(name, bytes, &manifest)?;
        eprintln!("[OK] {} envelope verified ({} bytes)", name, bytes.len());
    }

    Ok(())
}

#[test]
fn legacy_golden_provenance_and_limitations() -> Result<(), String> {
    eprintln!("Golden fixture provenance:");
    eprintln!("  Old production commit: {}", OLD_SHA);
    eprintln!("  Event kind: ActionScheduledTicket only");
    eprintln!("  Cases: 3 (small-canonical, high-values, max-attempt-capacity)");
    eprintln!("");
    eprintln!("Limitations:");
    eprintln!("  - Does not cover other JournalEvent variants");
    eprintln!("  - Does not cover pre-423d8ae8 layouts");
    eprintln!("  - Fail-closed behavior established for these specific cases");
    eprintln!("  - Universal legacy compatibility not claimed");
    Ok(())
}
