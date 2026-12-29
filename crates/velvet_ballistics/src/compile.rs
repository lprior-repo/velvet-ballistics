use crate::app_impl::prelude::*;
use std::io::Write;
use std::path::Path;

fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // A bare output filename has an empty parent, not a directory we can sync.
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let directory = std::fs::File::open(parent)?;
    let mut stage = tempfile::NamedTempFile::new_in(parent)?;
    stage.write_all(bytes)?;
    stage.as_file().sync_all()?;
    stage.persist(path).map_err(|error| error.error)?;
    directory.sync_all()
}

pub(crate) fn cmd_compile(
    workflow: &std::path::Path,
    emit: EmitTarget,
    out: &std::path::Path,
    output: OutputFormat,
) -> ExitCode {
    let bytes = match read_file(workflow, output, CliExitCode::CompileFailed) {
        Ok(b) => b,
        Err(code) => return code,
    };

    let compiled = match vb_compile::compile_workflow(&bytes) {
        Ok(c) => c,
        Err(errors) => {
            crate::source_diagnostic::report_compile_errors(
                &bytes,
                &errors.0,
                output,
                CliExitCode::CompileFailed,
            );
            return CliExitCode::CompileFailed.into();
        }
    };
    if let Err(code) = reject_unknown_actions(&compiled, output, CliExitCode::CompileFailed) {
        return code;
    }

    match emit {
        EmitTarget::Ir => {
            let parts = compiled.to_parts();
            let encoded = match postcard::to_allocvec(&parts) {
                Ok(data) => data,
                Err(e) => {
                    if output != OutputFormat::Text {
                        write_failure_message(
                            &format!("IR serialization error: {e}"),
                            output,
                            CliExitCode::CompileFailed,
                        );
                    } else {
                        errln!("IR serialization error: {e}");
                    }
                    return CliExitCode::CompileFailed.into();
                }
            };
            if let Err(e) = atomic_write(out, &encoded) {
                if output != OutputFormat::Text {
                    write_failure_message(
                        &format!("error writing {}: {e}", out.display()),
                        output,
                        CliExitCode::CompileFailed,
                    );
                } else {
                    errln!("error writing {}: {e}", out.display());
                }
                return CliExitCode::CompileFailed.into();
            }
            if output != OutputFormat::Text {
                emit_json_or_return!(
                    &serde_json::json!({
                        "success": true,
                        "output": out.display().to_string(),
                        "format": "ir"
                    }),
                    output,
                );
            } else {
                outln_or_return!("compiled IR written to {}", out.display());
            }
        }
        EmitTarget::Yaml => {
            let parts = compiled.to_parts();
            let yaml_str = match serde_saphyr::to_string(&parts) {
                Ok(s) => s,
                Err(e) => {
                    if output != OutputFormat::Text {
                        write_failure_message(
                            &format!("YAML serialization error: {e}"),
                            output,
                            CliExitCode::CompileFailed,
                        );
                    } else {
                        errln!("YAML serialization error: {e}");
                    }
                    return CliExitCode::CompileFailed.into();
                }
            };
            if let Err(e) = atomic_write(out, yaml_str.as_bytes()) {
                if output != OutputFormat::Text {
                    write_failure_message(
                        &format!("error writing {}: {e}", out.display()),
                        output,
                        CliExitCode::CompileFailed,
                    );
                } else {
                    errln!("error writing {}: {e}", out.display());
                }
                return CliExitCode::CompileFailed.into();
            }
            if output != OutputFormat::Text {
                emit_json_or_return!(
                    &serde_json::json!({
                        "success": true,
                        "output": out.display().to_string(),
                        "format": "yaml"
                    }),
                    output,
                );
            } else {
                outln_or_return!("compiled YAML written to {}", out.display());
            }
        }
        EmitTarget::Postcard => {
            let parts = compiled.to_parts();
            let encoded = match postcard::to_allocvec(&parts) {
                Ok(data) => data,
                Err(e) => {
                    if output != OutputFormat::Text {
                        write_failure_message(
                            &format!("postcard serialization error: {e}"),
                            output,
                            CliExitCode::CompileFailed,
                        );
                    } else {
                        errln!("postcard serialization error: {e}");
                    }
                    return CliExitCode::CompileFailed.into();
                }
            };
            if let Err(e) = atomic_write(out, &encoded) {
                if output != OutputFormat::Text {
                    write_failure_message(
                        &format!("error writing {}: {e}", out.display()),
                        output,
                        CliExitCode::CompileFailed,
                    );
                } else {
                    errln!("error writing {}: {e}", out.display());
                }
                return CliExitCode::CompileFailed.into();
            }
            if output != OutputFormat::Text {
                emit_json_or_return!(
                    &serde_json::json!({
                        "success": true,
                        "output": out.display().to_string(),
                        "format": "postcard"
                    }),
                    output,
                );
            } else {
                outln_or_return!("compiled postcard written to {}", out.display());
            }
        }
    }

    ExitCode::SUCCESS
}

#[cfg(test)]
mod atomic_tests {
    use super::*;
    use std::fs;

    #[test]
    fn vb121_compile_syncs_bare_relative_output() -> Result<(), Box<dyn std::error::Error>> {
        let file = tempfile::NamedTempFile::new_in(".")?;
        let name = file.path().file_name().ok_or("fixture filename")?;
        atomic_write(Path::new(name), b"compiled")?;
        check_assert_eq!(fs::read(file.path())?, b"compiled");
        file.close()?;
        Ok(())
    }

    #[test]
    fn vb121_compile_replaces_only_target_inode() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let out = dir.path().join("workflow.ir");
        let alias = dir.path().join("original");
        fs::write(&out, b"old")?;
        fs::hard_link(&out, &alias)?;
        let foreign = out.with_extension(format!("tmp-{}-0", std::process::id()));
        fs::write(&foreign, b"not a compiler temporary")?;
        atomic_write(&out, b"new")?;
        check_assert_eq!(fs::read(&out)?, b"new");
        check_assert_eq!(fs::read(alias)?, b"old");
        check_assert_eq!(fs::read(foreign)?, b"not a compiler temporary");
        check_assert_eq!(fs::read_dir(dir.path())?.count(), 3);
        Ok(())
    }

    #[test]
    fn vb121_compile_cleanup_on_rename_failure() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let out = dir.path().join("occupied");
        fs::create_dir(&out)?;
        check_condition!(atomic_write(&out, b"not published").is_err());
        check_condition!(out.is_dir());
        check_assert_eq!(fs::read_dir(dir.path())?.count(), 1);
        Ok(())
    }
}

#[cfg(test)]
#[path = "compile/publication_tests.rs"]
mod publication_tests;
