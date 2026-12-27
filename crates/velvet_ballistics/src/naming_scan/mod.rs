mod allowlist;
mod classify;
mod discovery;
mod legacy;
mod line_scan;
mod ordering;
mod types;

pub use classify::classify_occurrence;
pub use discovery::discover_scan_inputs;
pub use line_scan::scan_file;
pub use types::{
    AllowlistPolicy, CanonicalNameKind, CanonicalSpellingTable, ColumnNumber, LegacyAllowRule,
    LegacyException, LineNumber, NamingFinding, NamingScanError, OccurrenceClass, RepoPath,
    RepoRoot, ScanConfig, ScanInput, SpellingClass,
};
