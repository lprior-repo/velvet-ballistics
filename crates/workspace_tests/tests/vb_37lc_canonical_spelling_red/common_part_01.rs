use super::*;

pub(crate) fn exact_legacy_allowlist() -> Vec<LegacyAllowRule> {
    vec![
        LegacyAllowRule::RepositoryPath {
            path: CURRENT_REPOSITORY_PATH.to_string(),
        },
        LegacyAllowRule::MigrationReference {
            label: MIGRATION_LABEL.to_string(),
            artifact: MIGRATION_ARTIFACT.to_string(),
            legacy_text: LEGACY_PROJECT.to_string(),
        },
    ]
}

pub(crate) fn invalid_legacy_occurrence(remediation: &str) -> OccurrenceClass {
    OccurrenceClass::InvalidLegacy {
        spelling_class: SpellingClass::LegacyProjectSpelling,
        remediation: remediation.to_string(),
    }
}

pub(crate) fn finding(
    path: &str,
    line_number: u64,
    column_number: u64,
    remediation: &str,
) -> NamingFinding {
    finding_with_class(
        path,
        line_number,
        column_number,
        SpellingClass::LegacyProjectSpelling,
        remediation,
    )
}

pub(crate) fn finding_with_class(
    path: &str,
    line_number: u64,
    column_number: u64,
    spelling_class: SpellingClass,
    remediation: &str,
) -> NamingFinding {
    NamingFinding {
        path: repo_path(path),
        line: line(line_number),
        column: column(column_number),
        spelling_class,
        remediation: remediation.to_string(),
    }
}

pub(crate) fn text_scan_input(path: &str, contents: &str) -> ScanInput {
    ScanInput::Text {
        path: repo_path(path),
        contents: contents.to_string(),
    }
}

pub(crate) fn binary_scan_input(path: &str, bytes: Vec<u8>) -> ScanInput {
    ScanInput::Bytes {
        path: repo_path(path),
        bytes,
    }
}

pub(crate) fn repo_root(path: &str) -> RepoRoot {
    RepoRoot::new(PathBuf::from(path))
}

pub(crate) fn repo_path(path: &str) -> RepoPath {
    RepoPath::new(path)
}

pub(crate) fn line(value: u64) -> LineNumber {
    LineNumber::new(value)
}

pub(crate) fn column(value: u64) -> ColumnNumber {
    ColumnNumber::new(value)
}
