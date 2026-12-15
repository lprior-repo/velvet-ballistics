#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use std::fs;
use std::path::PathBuf;
use std::process::Command;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn make_test_env(name: &str) -> TestResult<PathBuf> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    let unique = format!("{}_{}", name, now.as_nanos());
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("manifest dir has parent")?
        .join("target")
        .join("error-exhaustiveness-tests")
        .join(&unique);
    fs::create_dir_all(&root)?;
    Ok(root)
}

fn create_file(root: &std::path::Path, path: &str, content: &str) -> TestResult<PathBuf> {
    let full_path = root.join(path);
    let dir = full_path.parent().ok_or("file path has parent directory")?;
    fs::create_dir_all(dir)?;
    fs::write(&full_path, content)?;
    Ok(full_path)
}

fn make_enum_file(root: &std::path::Path, variants: &str) -> TestResult<PathBuf> {
    let content = format!(
        "#[derive(Debug)]\n\
         pub enum IpcError {{\n{}\n\
         }}\n\
         impl IpcError {{\n\
         }}",
        variants
    );
    create_file(root, "crates/vb_ipc/src/error.rs", &content)
}

fn make_oracle_file(root: &std::path::Path, mentions: &str) -> TestResult<PathBuf> {
    let content = format!(
        "pub fn assert_typed_ipc_error(error: IpcError) -> bool {{\n\
         use IpcError::*;\n\
         match error {{\n{}\n\
         }}\n\
         }}",
        mentions
    );
    create_file(root, "fuzz/src/ipc_target.rs", &content)
}

fn make_wildcard_oracle(root: &std::path::Path, wildcard: &str) -> TestResult<PathBuf> {
    let typed_content = format!(
        "pub fn assert_typed_ipc_error(error: IpcError) -> bool {{\n\
         use IpcError::*;\n\
         match error {{\n{}\n\
         }}\n\
         }}",
        wildcard
    );
    create_file(root, "fuzz/src/ipc_target.rs", &typed_content)?;
    let proptest_content = format!(
        "pub fn assert_known_ipc_error(error: IpcError) -> bool {{\n\
         use IpcError::*;\n\
         match error {{\n{}\n\
         }}\n\
         }}",
        wildcard
    );
    create_file(
        root,
        "fuzz/tests/proptest_ipc_error_exhaustiveness.rs",
        &proptest_content,
    )?;
    Ok(root.join("fuzz/src/ipc_target.rs"))
}

fn make_full_oracle(root: &std::path::Path, mentions: &str) -> TestResult {
    let typed_content = format!(
        "pub fn assert_typed_ipc_error(error: IpcError) -> bool {{\n\
         use IpcError::*;\n\
         match error {{\n{}\n\
         }}\n\
         }}",
        mentions
    );
    create_file(root, "fuzz/src/ipc_target.rs", &typed_content)?;
    let proptest_content = format!(
        "pub fn assert_known_ipc_error(error: IpcError) -> bool {{\n\
         use IpcError::*;\n\
         match error {{\n{}\n\
         }}\n\
         }}",
        mentions
    );
    create_file(
        root,
        "fuzz/tests/proptest_ipc_error_exhaustiveness.rs",
        &proptest_content,
    )?;
    Ok(())
}

fn make_stubs(root: &std::path::Path) -> TestResult {
    create_file(
        root,
        "crates/vb_storage/src/error/mod.rs",
        "#[derive(Debug)]\npub enum JournalError { Foo }\n",
    )?;
    let journal_oracles = [
        "fuzz/src/journal_target/errors.rs",
        "fuzz/fuzz_targets/decode_record.rs",
        "fuzz/fuzz_targets/journal_decode.rs",
        "fuzz/tests/proptest_journal_error_exhaustiveness.rs",
    ];
    for (i, path) in journal_oracles.iter().enumerate() {
        let fn_name = if i == 3 {
            "assert_known_journal_error"
        } else {
            "assert_typed_journal_error"
        };
        create_file(
            root,
            path,
            &format!(
                "pub fn {}(e: JournalError) -> bool {{ use JournalError::Foo; matches!(e, Foo) }}",
                fn_name
            ),
        )?;
    }
    create_file(
        root,
        "fuzz/tests/proptest_ipc_error_exhaustiveness.rs",
        "pub fn assert_known_ipc_error(e: IpcError) -> bool { true }",
    )?;
    create_file(
        root,
        "crates/vb_validate/src/validation_errors.rs",
        "#[derive(Debug)]\npub enum ValidationError { Bar }\n",
    )?;
    create_file(
        root,
        "fuzz/src/validation_target/verifier.rs",
        "pub fn assert_typed_validation_error(e: ValidationError) -> bool { use ValidationError::Bar; matches!(e, Bar) }",
    )?;
    Ok(())
}

#[test]
fn attributed_multiline_enum_variants_are_parsed() -> TestResult {
    let root = make_test_env("attributed_multiline")?;
    make_stubs(&root)?;
    make_enum_file(
        &root,
        "#[error(\"full\")]\n\
         Full,\n\
         #[error(\"disconnected\")]\n\
         Disconnected,\n\
         #[error(\"too large\")]\n\
         PayloadTooLarge,\n",
    )?;
    make_full_oracle(
        &root,
        "IpcError::Full => true,\n\
         IpcError::Disconnected => true,\n\
         IpcError::PayloadTooLarge => true\n",
    )?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");

    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    ensure!(
        result.status.success(),
        "Expected success. stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    )?;
    Ok(())
}

#[test]
fn removing_required_mention_fails() -> TestResult {
    let root = make_test_env("removing_required_mention")?;
    make_stubs(&root)?;
    make_enum_file(
        &root,
        "#[error(\"full\")]\n\
         Full,\n\
         #[error(\"disconnected\")]\n\
         Disconnected,\n\
         #[error(\"too large\")]\n\
         PayloadTooLarge,\n",
    )?;
    make_oracle_file(
        &root,
        "Full => true,\n\
         Disconnected => true\n",
    )?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    let stderr = String::from_utf8_lossy(&result.stderr);
    ensure!(
        !result.status.success(),
        "Expected failure. stderr: {}",
        stderr
    )?;
    ensure!(
        stderr.contains("PayloadTooLarge"),
        "Expected PayloadTooLarge in error. stderr: {}",
        stderr
    )?;
    Ok(())
}

#[test]
fn empty_enum_fails() -> TestResult {
    let root = make_test_env("empty_enum")?;
    make_stubs(&root)?;
    make_enum_file(&root, "")?;
    make_oracle_file(&root, "Full => true")?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    let stderr = String::from_utf8_lossy(&result.stderr);
    ensure!(
        !result.status.success(),
        "Expected failure. stderr: {}",
        stderr
    )?;
    ensure!(
        stderr.contains("no variants parsed") || stderr.contains("parse failed"),
        "Expected empty variant error. stderr: {}",
        stderr
    )?;
    Ok(())
}

#[test]
fn enum_with_only_attributes_fails() -> TestResult {
    let root = make_test_env("enum_only_attributes")?;
    make_stubs(&root)?;
    make_enum_file(
        &root,
        "#[error(\"full\")]\n\
         // not a variant\n\
         // another comment\n",
    )?;
    make_oracle_file(&root, "Full => true")?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    let stderr = String::from_utf8_lossy(&result.stderr);
    ensure!(
        !result.status.success(),
        "Expected failure. stderr: {}",
        stderr
    )?;
    ensure!(
        stderr.contains("no variants parsed") || stderr.contains("parse failed"),
        "Expected empty variant error. stderr: {}",
        stderr
    )?;
    Ok(())
}

#[test]
fn variants_with_data_fields_are_parsed() -> TestResult {
    let root = make_test_env("variants_with_data")?;
    make_stubs(&root)?;
    make_enum_file(
        &root,
        "#[error(\"full\")]\n\
         Full,\n\
         #[error(\"size mismatch\")]\n\
         SizeMismatch { expected: usize, actual: usize },\n\
         #[error(\"version error\")]\n\
         VersionError(u16),\n",
    )?;
    make_full_oracle(
        &root,
        "IpcError::Full => true,\n\
         IpcError::SizeMismatch { .. } => true,\n\
         IpcError::VersionError(_) => true\n",
    )?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    ensure!(
        result.status.success(),
        "Expected success. stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    )?;
    Ok(())
}

#[test]
fn block_and_line_comments_are_stripped() -> TestResult {
    let root = make_test_env("comments_stripped")?;
    make_stubs(&root)?;
    let content = r#"#[derive(Debug)]
pub enum IpcError {
    // Full queue
    #[error("full")]
    Full,
    /* Block comment
       spanning multiple lines */
    #[error("disconnected")]
    Disconnected,
}
impl IpcError {
    // method here
}"#;
    let dir = root.join("crates/vb_ipc/src");
    fs::create_dir_all(&dir)?;
    let path = dir.join("error.rs");
    fs::write(&path, content)?;

    make_full_oracle(
        &root,
        "IpcError::Full => true,\n\
         IpcError::Disconnected => true\n",
    )?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    ensure!(
        result.status.success(),
        "Expected success. stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    )?;
    Ok(())
}

#[test]
fn graceful_wildcard_empty_braces_fails() -> TestResult {
    let root = make_test_env("wildcard_empty_braces")?;
    make_stubs(&root)?;
    make_enum_file(
        &root,
        "#[error(\"full\")]\n\
         Full,\n\
         #[error(\"disconnected\")]\n\
         Disconnected,\n",
    )?;
    make_wildcard_oracle(&root, "_ => {}")?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    let stderr = String::from_utf8_lossy(&result.stderr);
    ensure!(
        !result.status.success(),
        "Expected failure. stderr: {}",
        stderr
    )?;
    ensure!(
        stderr.contains("graceful wildcard"),
        "Expected wildcard error. stderr: {}",
        stderr
    )?;
    Ok(())
}

#[test]
fn graceful_wildcard_ok_empty_tuple_fails() -> TestResult {
    let root = make_test_env("wildcard_ok_empty_tuple")?;
    make_stubs(&root)?;
    make_enum_file(
        &root,
        "#[error(\"full\")]\n\
         Full,\n\
         #[error(\"disconnected\")]\n\
         Disconnected,\n",
    )?;
    make_wildcard_oracle(&root, "_ => Ok(())")?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    let stderr = String::from_utf8_lossy(&result.stderr);
    ensure!(
        !result.status.success(),
        "Expected failure. stderr: {}",
        stderr
    )?;
    ensure!(
        stderr.contains("graceful wildcard"),
        "Expected wildcard error. stderr: {}",
        stderr
    )?;
    Ok(())
}

#[test]
fn graceful_wildcard_empty_tuple_fails() -> TestResult {
    let root = make_test_env("wildcard_empty_tuple")?;
    make_stubs(&root)?;
    make_enum_file(
        &root,
        "#[error(\"full\")]\n\
         Full,\n\
         #[error(\"disconnected\")]\n\
         Disconnected,\n",
    )?;
    make_wildcard_oracle(&root, "_ => ()")?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    let stderr = String::from_utf8_lossy(&result.stderr);
    ensure!(
        !result.status.success(),
        "Expected failure. stderr: {}",
        stderr
    )?;
    ensure!(
        stderr.contains("graceful wildcard"),
        "Expected wildcard error. stderr: {}",
        stderr
    )?;
    Ok(())
}

#[test]
fn enum_not_found_fails() -> TestResult {
    let root = make_test_env("enum_not_found")?;
    make_stubs(&root)?;
    let dir = root.join("crates/vb_ipc/src");
    fs::create_dir_all(&dir)?;
    let path = dir.join("error.rs");
    fs::write(&path, "// no enum here\n")?;
    make_oracle_file(&root, "Full => true")?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    let stderr = String::from_utf8_lossy(&result.stderr);
    ensure!(
        !result.status.success(),
        "Expected failure. stderr: {}",
        stderr
    )?;
    Ok(())
}

#[test]
fn function_not_found_in_oracle_fails() -> TestResult {
    let root = make_test_env("function_not_found")?;
    make_stubs(&root)?;
    make_enum_file(&root, "#[error(\"full\")]\nFull,\n")?;
    let dir = root.join("fuzz/src");
    fs::create_dir_all(&dir)?;
    let path = dir.join("ipc_target.rs");
    fs::write(&path, "// no function here\n")?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    let stderr = String::from_utf8_lossy(&result.stderr);
    ensure!(
        !result.status.success(),
        "Expected failure. stderr: {}",
        stderr
    )?;
    Ok(())
}

#[test]
fn missing_enum_file_fails() -> TestResult {
    let root = make_test_env("missing_enum_file")?;
    make_stubs(&root)?;
    make_oracle_file(&root, "Full => true")?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    ensure!(!result.status.success(), "Expected failure")?;
    Ok(())
}

#[test]
fn variant_count_in_success_output() -> TestResult {
    let root = make_test_env("variant_count")?;
    make_stubs(&root)?;
    make_enum_file(
        &root,
        "#[error(\"full\")]\n\
         Full,\n\
         #[error(\"disconnected\")]\n\
         Disconnected,\n\
         #[error(\"too large\")]\n\
         PayloadTooLarge,\n\
         #[error(\"timeout\")]\n\
         Timeout,\n",
    )?;
    make_full_oracle(
        &root,
        "IpcError::Full => true,\n\
         IpcError::Disconnected => true,\n\
         IpcError::PayloadTooLarge => true,\n\
         IpcError::Timeout => true\n",
    )?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    ensure!(
        result.status.success(),
        "Expected success. stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    )?;
    let stdout = String::from_utf8_lossy(&result.stdout);
    ensure!(
        stdout.contains("4 variants"),
        "Expected variant count 4 in output. stdout: {}",
        stdout
    )?;
    Ok(())
}

#[test]
fn duplicate_mentions_count_once() -> TestResult {
    let root = make_test_env("duplicate_mentions")?;
    make_stubs(&root)?;
    make_enum_file(
        &root,
        "#[error(\"full\")]\n\
         Full,\n\
         #[error(\"disconnected\")]\n\
         Disconnected,\n",
    )?;
    make_full_oracle(
        &root,
        "IpcError::Full => true,\n\
         IpcError::Full => true,\n\
         IpcError::Disconnected => true\n",
    )?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    ensure!(
        result.status.success(),
        "Expected success. stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    )?;
    Ok(())
}

#[test]
fn mention_outside_oracle_function_not_counted() -> TestResult {
    let root = make_test_env("mention_outside_function")?;
    make_stubs(&root)?;
    make_enum_file(
        &root,
        "#[error(\"full\")]\n\
         Full,\n\
         #[error(\"disconnected\")]\n\
         Disconnected,\n",
    )?;
    let content = "pub fn assert_typed_ipc_error(error: IpcError) -> bool {\n\
         use IpcError::*;\n\
         match error {\n\
             Full => true\n\
         }\n\
     }\n\
     // Disconnected should be handled\n\
     fn other_function() {\n\
         // IpcError::Disconnected is mentioned here but not in oracle\n\
     }";
    let dir = root.join("fuzz/src");
    fs::create_dir_all(&dir)?;
    let path = dir.join("ipc_target.rs");
    fs::write(&path, content)?;

    let proptest_content = "pub fn assert_known_ipc_error(error: IpcError) -> bool {\n\
         use IpcError::*;\n\
         match error {\n\
             Full => true\n\
         }\n\
     }";
    let proptest_dir = root.join("fuzz/tests");
    fs::create_dir_all(&proptest_dir)?;
    let proptest_path = proptest_dir.join("proptest_ipc_error_exhaustiveness.rs");
    fs::write(&proptest_path, proptest_content)?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    let stderr = String::from_utf8_lossy(&result.stderr);
    ensure!(
        !result.status.success(),
        "Expected failure. stderr: {}",
        stderr
    )?;
    ensure!(
        stderr.contains("Disconnected"),
        "Expected Disconnected in error. stderr: {}",
        stderr
    )?;
    Ok(())
}

#[test]
fn nested_braces_in_enum_body() -> TestResult {
    let root = make_test_env("nested_enum_braces")?;
    make_stubs(&root)?;
    let content = "#[derive(Debug)]\npub enum IpcError {\n    Full,\n    Config { params: HashMap<String, String> }\n}\nimpl IpcError {}\n";
    let dir = root.join("crates/vb_ipc/src");
    fs::create_dir_all(&dir)?;
    let path = dir.join("error.rs");
    fs::write(&path, content)?;

    make_full_oracle(
        &root,
        "IpcError::Full => true,\n\
         IpcError::Config { .. } => true\n",
    )?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    ensure!(
        result.status.success(),
        "Expected success. stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    )?;
    Ok(())
}

#[test]
fn missing_root_argument_fails() -> TestResult {
    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary).output()?;

    ensure!(
        !result.status.success(),
        "Expected failure without root argument"
    )?;
    let stderr = String::from_utf8_lossy(&result.stderr);
    ensure!(
        stderr.contains("Missing required root path argument"),
        "Expected root argument error. stderr: {}",
        stderr
    )?;
    Ok(())
}

#[test]
fn duplicate_enum_variant_names_deduplicated() -> TestResult {
    let root = make_test_env("duplicate_enum_variants")?;
    make_stubs(&root)?;
    let content = "#[derive(Debug)]\npub enum IpcError {\n    Full,\n    Full,\n    Disconnected,\n    Disconnected,\n    Timeout\n}\nimpl IpcError {}\n";
    let dir = root.join("crates/vb_ipc/src");
    fs::create_dir_all(&dir)?;
    let path = dir.join("error.rs");
    fs::write(&path, content)?;

    make_full_oracle(
        &root,
        "IpcError::Full => true,\n\
         IpcError::Disconnected => true,\n\
         IpcError::Timeout => true\n",
    )?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    ensure!(
        result.status.success(),
        "Expected success with deduplicated variants. stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    )?;
    let stdout = String::from_utf8_lossy(&result.stdout);
    ensure!(
        stdout.contains("3 variants"),
        "Expected variant count 3 (deduplicated). stdout: {}",
        stdout
    )?;
    Ok(())
}

#[test]
fn multiline_struct_field_variants_parsed() -> TestResult {
    let root = make_test_env("multiline_struct_fields")?;
    make_stubs(&root)?;
    let content = "#[derive(Debug)]\npub enum IpcError {\n\
    #[error(\"size mismatch\")]\n\
    SizeMismatch {\n\
        expected: EventSeq,\n\
        actual: RunId,\n\
    },\n\
    #[error(\"version\")]\n\
    VersionError(u16),\n\
}\nimpl IpcError {}\n";
    let dir = root.join("crates/vb_ipc/src");
    fs::create_dir_all(&dir)?;
    let path = dir.join("error.rs");
    fs::write(&path, content)?;

    make_full_oracle(
        &root,
        "IpcError::SizeMismatch { .. } => true,\n\
         IpcError::VersionError(_) => true\n",
    )?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    ensure!(
        result.status.success(),
        "Expected success with multiline struct variants. stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    )?;
    Ok(())
}

#[test]
fn unrelated_function_mention_not_counted() -> TestResult {
    let root = make_test_env("unrelated_function")?;
    make_stubs(&root)?;
    make_enum_file(
        &root,
        "#[error(\"full\")]\n\
         Full,\n\
         #[error(\"disconnected\")]\n\
         Disconnected,\n\
         #[error(\"timeout\")]\n\
         Timeout,\n",
    )?;

    let content = "pub fn assert_typed_ipc_error(error: IpcError) -> bool {\n\
         use IpcError::*;\n\
         match error {\n\
             IpcError::Full => true,\n\
             IpcError::Timeout => true\n\
         }\n\
     }\n\
     fn other_unrelated_function() {\n\
         let e = IpcError::Disconnected;\n\
         // This mention should NOT count toward oracle coverage\n\
     }\n\
     // IpcError::Disconnected in a comment also should not count\n";
    let dir = root.join("fuzz/src");
    fs::create_dir_all(&dir)?;
    let path = dir.join("ipc_target.rs");
    fs::write(&path, content)?;

    let proptest_content = "pub fn assert_known_ipc_error(error: IpcError) -> bool {\n\
         use IpcError::*;\n\
         match error {\n\
             IpcError::Full => true,\n\
             IpcError::Disconnected => true,\n\
             IpcError::Timeout => true\n\
         }\n\
     }";
    let proptest_dir = root.join("fuzz/tests");
    fs::create_dir_all(&proptest_dir)?;
    let proptest_path = proptest_dir.join("proptest_ipc_error_exhaustiveness.rs");
    fs::write(&proptest_path, proptest_content)?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    let stderr = String::from_utf8_lossy(&result.stderr);
    ensure!(
        !result.status.success(),
        "Expected failure because Disconnected not in oracle. stderr: {}",
        stderr
    )?;
    ensure!(
        stderr.contains("Disconnected"),
        "Expected Disconnected in error. stderr: {}",
        stderr
    )?;
    ensure!(
        !stderr.contains("Full"),
        "Full should not be reported as missing. stderr: {}",
        stderr
    )?;
    Ok(())
}

#[test]
fn all_seven_output_count_lines() -> TestResult {
    let root = &make_test_env("seven_count_lines")?;

    let journal_enum = "#[derive(Debug)]\n\
        pub enum JournalError {\n\
        #[error(\"foo\")]\n\
        Foo,\n\
        #[error(\"bar\")]\n\
        Bar,\n\
        #[error(\"baz\")]\n\
        Baz,\n\
        #[error(\"qux\")]\n\
        Qux,\n\
        #[error(\"quux\")]\n\
        Quux\n\
        }\n";
    create_file(root, "crates/vb_storage/src/error/mod.rs", journal_enum)?;

    let journal_oracles = [
        "fuzz/src/journal_target/errors.rs",
        "fuzz/fuzz_targets/decode_record.rs",
        "fuzz/fuzz_targets/journal_decode.rs",
        "fuzz/tests/proptest_journal_error_exhaustiveness.rs",
    ];
    for (i, path) in journal_oracles.iter().enumerate() {
        let fn_name = if i == 3 {
            "assert_known_journal_error"
        } else {
            "assert_typed_journal_error"
        };
        let oracle_content = &format!(
            "pub fn {}(e: JournalError) -> bool {{\n\
            use JournalError::*;\n\
            matches!(e, JournalError::Foo | JournalError::Bar | JournalError::Baz | JournalError::Qux | JournalError::Quux)\n\
        }}",
            fn_name
        );
        create_file(root, path, oracle_content)?;
    }

    let ipc_enum = "#[derive(Debug)]\n\
        pub enum IpcError {\n\
        #[error(\"a\")]\n\
        A,\n\
        #[error(\"b\")]\n\
        B,\n\
        #[error(\"c\")]\n\
        C\n\
        }\n";
    create_file(root, "crates/vb_ipc/src/error.rs", ipc_enum)?;
    let ipc_oracles = [
        "fuzz/src/ipc_target.rs",
        "fuzz/tests/proptest_ipc_error_exhaustiveness.rs",
    ];
    for (i, path) in ipc_oracles.iter().enumerate() {
        let fn_name = if i == 0 {
            "assert_typed_ipc_error"
        } else {
            "assert_known_ipc_error"
        };
        let oracle_content = &format!(
            "pub fn {}(e: IpcError) -> bool {{\n\
            use IpcError::*;\n\
            matches!(e, IpcError::A | IpcError::B | IpcError::C)\n\
        }}",
            fn_name
        );
        create_file(root, path, oracle_content)?;
    }

    let val_enum = "#[derive(Debug)]\n\
        pub enum ValidationError {\n\
        #[error(\"x\")]\n\
        X,\n\
        #[error(\"y\")]\n\
        Y\n\
        }\n";
    create_file(
        root,
        "crates/vb_validate/src/validation_errors.rs",
        val_enum,
    )?;
    let val_oracle = "pub fn assert_typed_validation_error(e: ValidationError) -> bool {\n\
        use ValidationError::*;\n\
        matches!(e, ValidationError::X | ValidationError::Y)\n\
    }";
    create_file(root, "fuzz/src/validation_target/verifier.rs", val_oracle)?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    ensure!(
        result.status.success(),
        "Expected success. stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    )?;

    let stdout = String::from_utf8_lossy(&result.stdout);

    ensure!(
        stdout.contains("JournalError in fuzz/src/journal_target/errors.rs::assert_typed_journal_error: 5 variants")
            && stdout.contains("JournalError in fuzz/fuzz_targets/decode_record.rs::assert_typed_journal_error: 5 variants")
            && stdout.contains("JournalError in fuzz/fuzz_targets/journal_decode.rs::assert_typed_journal_error: 5 variants")
            && stdout.contains("JournalError in fuzz/tests/proptest_journal_error_exhaustiveness.rs::assert_known_journal_error: 5 variants"),
        "Expected 4 JournalError lines with 5 variants. stdout: {}",
        stdout
    )?;

    ensure!(
        stdout.contains("IpcError in fuzz/src/ipc_target.rs::assert_typed_ipc_error: 3 variants")
            && stdout.contains("IpcError in fuzz/tests/proptest_ipc_error_exhaustiveness.rs::assert_known_ipc_error: 3 variants"),
        "Expected 2 IpcError lines with 3 variants. stdout: {}",
        stdout
    )?;

    ensure!(
        stdout.contains("ValidationError in fuzz/src/validation_target/verifier.rs::assert_typed_validation_error: 2 variants"),
        "Expected 1 ValidationError line with 2 variants. stdout: {}",
        stdout
    )?;

    let lines: Vec<&str> = stdout.lines().collect();
    let ok_lines: Vec<&str> = lines
        .iter()
        .filter(|l| l.contains("variants"))
        .copied()
        .collect();
    try_assert_eq!(
        ok_lines.len(),
        7,
        "Expected exactly 7 variant count lines. stdout: {}",
        stdout
    )?;
    Ok(())
}

#[test]
fn multiple_independent_failures_all_reported() -> TestResult {
    let root = &make_test_env("multiple_failures")?;

    create_file(
        root,
        "crates/vb_storage/src/error/mod.rs",
        "#[derive(Debug)]\npub enum JournalError {}\n",
    )?;
    for (i, path) in [
        "fuzz/src/journal_target/errors.rs",
        "fuzz/fuzz_targets/decode_record.rs",
        "fuzz/fuzz_targets/journal_decode.rs",
        "fuzz/tests/proptest_journal_error_exhaustiveness.rs",
    ]
    .iter()
    .enumerate()
    {
        let fn_name = if i == 3 {
            "assert_known_journal_error"
        } else {
            "assert_typed_journal_error"
        };
        create_file(
            root,
            path,
            &format!("pub fn {}(e: JournalError) -> bool {{ true }}", fn_name),
        )?;
    }

    let ipc_enum = "#[derive(Debug)]\n\
        pub enum IpcError {\n\
        #[error(\"a\")]\n\
        A,\n\
        #[error(\"b\")]\n\
        B,\n\
        #[error(\"c\")]\n\
        C\n\
        }\n";
    create_file(root, "crates/vb_ipc/src/error.rs", ipc_enum)?;
    create_file(
        root,
        "fuzz/src/ipc_target.rs",
        "pub fn assert_typed_ipc_error(e: IpcError) -> bool {\n\
        use IpcError::*;\n\
        matches!(e, IpcError::A | IpcError::B)\n\
    }",
    )?;
    create_file(
        root,
        "fuzz/tests/proptest_ipc_error_exhaustiveness.rs",
        "pub fn assert_known_ipc_error(e: IpcError) -> bool {\n\
        use IpcError::*;\n\
        matches!(e, IpcError::A | IpcError::B | IpcError::C)\n\
    }",
    )?;

    let val_enum = "#[derive(Debug)]\n\
        pub enum ValidationError {\n\
        #[error(\"x\")]\n\
        X\n\
        }\n";
    create_file(
        root,
        "crates/vb_validate/src/validation_errors.rs",
        val_enum,
    )?;
    create_file(
        root,
        "fuzz/src/validation_target/verifier.rs",
        "pub fn assert_typed_validation_error(e: ValidationError) -> bool {\n\
        use ValidationError::*;\n\
        matches!(e, ValidationError::X)\n\
    }",
    )?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    try_assert_eq!(
        result.status.code(),
        Some(1),
        "Expected exit code 1. Got: {:?}",
        result.status.code()
    )?;

    let stderr = String::from_utf8_lossy(&result.stderr);

    ensure!(
        stderr.contains("JournalError enum parse failed"),
        "Expected JournalError enum parse failed. stderr: {}",
        stderr
    )?;

    ensure!(
        stderr.contains("IpcError missing in fuzz/src/ipc_target.rs::assert_typed_ipc_error: C"),
        "Expected C missing in first IpcError oracle. stderr: {}",
        stderr
    )?;

    ensure!(
        !stderr.contains("proptest_ipc_error_exhaustiveness"),
        "Second IpcError oracle should be complete. stderr: {}",
        stderr
    )?;

    let stdout = String::from_utf8_lossy(&result.stdout);
    ensure!(
        stdout.contains("ValidationError in fuzz/src/validation_target/verifier.rs::assert_typed_validation_error: 1 variants"),
        "Expected ValidationError OK line. stdout: {}",
        stdout
    )?;
    Ok(())
}

#[test]
fn sorted_missing_variants_in_error_message() -> TestResult {
    let root = make_test_env("sorted_missing")?;
    make_stubs(&root)?;
    make_enum_file(
        &root,
        "#[error(\"z\")]\n\
         Zebra,\n\
         #[error(\"y\")]\n\
         Yellow,\n\
         #[error(\"x\")]\n\
         Xray,\n\
         #[error(\"w\")]\n\
         Whiskey,\n",
    )?;

    make_oracle_file(&root, "Zebra => true")?;

    let binary = env!("CARGO_BIN_EXE_check-error-exhaustiveness");
    let result = Command::new(binary)
        .args([root.to_str().ok_or("root path must be valid UTF-8")?])
        .output()?;

    let stderr = String::from_utf8_lossy(&result.stderr);
    ensure!(
        !result.status.success(),
        "Expected failure. stderr: {}",
        stderr
    )?;

    ensure!(
        stderr.contains("Whiskey, Xray, Yellow"),
        "Expected sorted missing variants. stderr: {}",
        stderr
    )?;
    Ok(())
}
