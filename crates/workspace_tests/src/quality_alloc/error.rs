//! Failure modes of the hot-path allocation gate.

use std::io;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub(crate) enum AllocCheckError {
    #[error("required tool `{tool}` is not installed or not on PATH")]
    ToolMissing { tool: &'static str },
    #[error("failed to run `{tool}`: {source}")]
    Spawn {
        tool: &'static str,
        #[source]
        source: io::Error,
    },
    #[error("`cargo test --no-run` failed: {stderr}")]
    CargoBuild { stderr: String },
    #[error("cargo reported no test executable for `quality_alloc_probe`")]
    ExecutableNotFound,
    #[error("cargo emitted a non-JSON line: {source}")]
    CargoJson {
        #[source]
        source: serde_json::Error,
    },
    #[error("expected exactly one heaptrack data file in {dir}, found {count}")]
    DataFileCount { dir: PathBuf, count: usize },
    #[error("`heaptrack_print` failed: {stderr}")]
    PrintFailed { stderr: String },
    #[error("heaptrack recorded no allocation stacks for `{test}`")]
    NoStacks { test: String },
    #[error("malformed flamegraph stack line: {line}")]
    MalformedStack { line: String },
    #[error("io error: {0}")]
    Io(#[from] io::Error),
}
