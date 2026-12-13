//! Generator behind `quality-repro prop-test new <name>` and
//! `quality-repro fuzz-target new <name>`.
//!
//! Each call writes one runnable check over a real codec (`vb_storage::slot_extra`
//! for property tests, the `vb_ipc` frame header for fuzz targets), registers it in
//! the owning Cargo manifest, and never overwrites an existing file or manifest
//! entry. Paths are relative to the repository root, where the command runs.

use std::fs::{self, OpenOptions};
use std::io::Write;

use serde_json::{Value, json};

const WORKSPACE_TESTS_DIR: &str = "crates/workspace_tests";
const WORKSPACE_TESTS_MANIFEST: &str = "crates/workspace_tests/Cargo.toml";
const FUZZ_TARGET_DIR: &str = "fuzz/fuzz_targets";
const FUZZ_MANIFEST: &str = "fuzz/Cargo.toml";
const MAX_NAME_LEN: usize = 64;
const NAME_PLACEHOLDER: &str = "@NAME@";

const PROPTEST_TEMPLATE: &str = r#"#![forbid(unsafe_code)]

//! Generated property checks for `@NAME@`.
//!
//! Domain: the SlotWritten extra envelope codec in `vb_storage::slot_extra`.
//!   (a) encode then decode returns the same taint and frame-extra bytes;
//!   (b) decoding arbitrary bytes yields a value or `DecodeFailed`, never another error.

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;
use vb_core::Taint;
use vb_storage::slot_extra::{
    DecodedSlotWrittenExtra, SlotWrittenExtraError, decode_slot_written_extra,
    encode_slot_written_extra,
};

fn taint_strategy() -> impl Strategy<Value = Taint> {
    prop_oneof![
        Just(Taint::Clean),
        Just(Taint::DerivedFromSecret),
        Just(Taint::Secret),
        Just(Taint::Random),
        Just(Taint::TimeDependent),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn slot_written_extra_round_trips(
        taint in taint_strategy(),
        frame_extra in proptest::option::of(proptest::collection::vec(any::<u8>(), 0..256)),
    ) {
        let encoded = encode_slot_written_extra(taint, frame_extra.clone())
            .map_err(|err| TestCaseError::fail(format!("encode failed: {err:?}")))?;
        match decode_slot_written_extra(&encoded) {
            Ok(DecodedSlotWrittenExtra::Envelope(envelope)) => {
                prop_assert_eq!(envelope.taint, taint);
                prop_assert_eq!(envelope.frame_extra, frame_extra);
            }
            other => {
                return Err(TestCaseError::fail(format!(
                    "encoded envelope decoded as {other:?}"
                )));
            }
        }
    }

    #[test]
    fn arbitrary_bytes_decode_to_value_or_decode_failed(
        bytes in proptest::collection::vec(any::<u8>(), 0..512),
    ) {
        if let Err(err) = decode_slot_written_extra(&bytes) {
            prop_assert_eq!(err, SlotWrittenExtraError::DecodeFailed);
        }
    }
}
"#;

const FUZZ_TEMPLATE: &str = r#"//! Generated fuzz target `@NAME@` for the IPC frame header codec (`vb_ipc`).
//!
//! Oracle: a header that decodes must re-encode to exactly the bytes it was
//! decoded from. Inputs shorter than the fixed header are skipped; decode errors
//! are typed `IpcError` values and are not failures.

#![no_main]

use libfuzzer_sys::fuzz_target;
use vb_ipc::{IPC_HEADER_LEN, decode_frame_header};

fuzz_target!(|data: &[u8]| {
    let Some(bytes) = data.first_chunk::<IPC_HEADER_LEN>() else {
        return;
    };
    let Ok(header) = decode_frame_header(bytes) else {
        return;
    };
    let reencoded = header.encode().ok();
    assert_eq!(
        reencoded.as_ref().map(|encoded| encoded.as_slice()),
        Some(bytes.as_slice()),
        "decoded IPC header must re-encode to its input bytes"
    );
});
"#;

/// Everything needed to create one check, computed before any file is touched.
struct Plan {
    kind: &'static str,
    source_path: String,
    source: String,
    manifest_path: &'static str,
    manifest_block: String,
    /// Manifest lines that mean this target is already registered.
    manifest_claims: [String; 2],
}

pub(super) fn create(kind: &str, name: &str) -> Result<Value, String> {
    validate_name(name)?;
    let plan = match kind {
        "prop-test" => plan_prop_test(name),
        "fuzz-target" => plan_fuzz_target(name),
        other => {
            return Err(format!(
                "unknown kind `{other}`; expected `prop-test` or `fuzz-target`"
            ));
        }
    };
    apply(&plan)
}

fn validate_name(name: &str) -> Result<(), String> {
    let mut chars = name.chars();
    let valid_first = chars.next().is_some_and(|c| c.is_ascii_lowercase());
    let valid_rest = chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if valid_first && valid_rest && name.len() <= MAX_NAME_LEN {
        Ok(())
    } else {
        Err(format!(
            "invalid name `{name}`: use 1-{MAX_NAME_LEN} chars, start with a-z, then a-z, 0-9 or _"
        ))
    }
}

fn plan_prop_test(name: &str) -> Plan {
    let stem = format!("proptest_{name}");
    let manifest_path = format!("tests/{stem}.rs");
    Plan {
        kind: "prop-test",
        source_path: format!("{WORKSPACE_TESTS_DIR}/{manifest_path}"),
        source: PROPTEST_TEMPLATE.replace(NAME_PLACEHOLDER, name),
        manifest_path: WORKSPACE_TESTS_MANIFEST,
        manifest_block: format!("\n[[test]]\nname = \"{stem}\"\npath = \"{manifest_path}\"\n"),
        manifest_claims: [
            format!("name = \"{stem}\""),
            format!("path = \"{manifest_path}\""),
        ],
    }
}

fn plan_fuzz_target(name: &str) -> Plan {
    let manifest_path = format!("fuzz_targets/{name}.rs");
    Plan {
        kind: "fuzz-target",
        source_path: format!("{FUZZ_TARGET_DIR}/{name}.rs"),
        source: FUZZ_TEMPLATE.replace(NAME_PLACEHOLDER, name),
        manifest_path: FUZZ_MANIFEST,
        manifest_block: format!(
            "\n[[bin]]\nname = \"{name}\"\npath = \"{manifest_path}\"\n\
             test = false\ndoc = false\nbench = false\n"
        ),
        manifest_claims: [
            format!("name = \"{name}\""),
            format!("path = \"{manifest_path}\""),
        ],
    }
}

/// Writes the source file, then swaps in the manifest with the new target.
/// Any failure after the source file exists removes it again.
fn apply(plan: &Plan) -> Result<Value, String> {
    // Lock a stable inode: replacing a locked manifest would release later writers
    // onto a different inode while an earlier reader still held stale contents.
    fs::create_dir_all("target/quality-repro").map_err(|err| err.to_string())?;
    let lock = OpenOptions::new().write(true).create(true).truncate(false)
        .open("target/quality-repro/generate.lock").map_err(|err| err.to_string())?;
    lock.lock().map_err(|err| format!("lock generator: {err}"))?;
    let metadata = fs::symlink_metadata(plan.manifest_path).map_err(|err| err.to_string())?;
    if !metadata.is_file() {
        return Err(format!("not a regular manifest: {}", plan.manifest_path));
    }
    let manifest = fs::read_to_string(plan.manifest_path)
        .map_err(|err| format!("read {}: {err}", plan.manifest_path))?;
    let already_registered = manifest.lines().map(str::trim).any(|line| {
        plan.manifest_claims
            .iter()
            .any(|claim| claim.as_str() == line)
    });
    if already_registered {
        return Err(format!(
            "{} already registers this target",
            plan.manifest_path
        ));
    }
    let updated = append_block(manifest, &plan.manifest_block);

    write_new(&plan.source_path, &plan.source)?;
    replace_file(plan.manifest_path, &updated).map_err(|err| rollback(err, &plan.source_path))?;

    Ok(json!({
        "status": "pass",
        "kind": plan.kind,
        "paths": [plan.source_path, plan.manifest_path],
    }))
}

fn append_block(mut manifest: String, block: &str) -> String {
    if !manifest.ends_with('\n') {
        manifest.push('\n');
    }
    manifest.push_str(block);
    manifest
}

/// Creates a file that must not already exist.
fn write_new(path: &str, contents: &str) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|err| format!("refusing to overwrite or create {path}: {err}"))?;
    file.write_all(contents.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|err| rollback(format!("write {path}: {err}"), path))
}

/// Replaces `path` through a staged sibling file so readers never see a partial manifest.
fn replace_file(path: &str, contents: &str) -> Result<(), String> {
    let staged = format!("{path}.vb-generate.tmp");
    let permissions = fs::metadata(path).map_err(|err| err.to_string())?.permissions();
    write_new(&staged, contents)?;
    fs::set_permissions(&staged, permissions)
        .and_then(|()| fs::rename(&staged, path))
        .map_err(|err| rollback(format!("replace {path}: {err}"), &staged))
}

/// Removes a file this generator created, reporting a failed removal alongside the cause.
fn rollback(message: String, path: &str) -> String {
    match fs::remove_file(path) {
        Ok(()) => message,
        Err(err) => format!("{message}; also failed to remove {path}: {err}"),
    }
}
