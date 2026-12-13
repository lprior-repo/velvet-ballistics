use std::io;
use std::process::{Command, Output};

use super::error::AllocCheckError;

pub(crate) fn run(tool: &'static str, command: &mut Command) -> Result<Output, AllocCheckError> {
    command.output().map_err(|source| match source.kind() {
        io::ErrorKind::NotFound => AllocCheckError::ToolMissing { tool },
        _ => AllocCheckError::Spawn { tool, source },
    })
}
