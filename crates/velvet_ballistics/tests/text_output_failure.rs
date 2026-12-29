#![forbid(unsafe_code)]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;

use std::process::Command;
type Check = Result<(), Box<dyn std::error::Error>>;

fn check_pipe(command: &mut Command, prefix: &str) -> Check {
    let good = command.output()?;
    check_condition!(good.status.success(), "{good:?}");
    check_condition!(String::from_utf8(good.stdout)?.starts_with(prefix));
    let (reader, writer) = std::io::pipe()?;
    drop(reader);
    let failed = command.stdout(writer).output()?;
    let diagnostic = String::from_utf8(failed.stderr)?;
    check_assert_eq!(failed.status.code(), Some(5), "{diagnostic}");
    check_assert_eq!(diagnostic.lines().count(), 1, "{diagnostic}");
    check_condition!(
        diagnostic.contains("stdout write failed: Broken pipe"),
        "{diagnostic}"
    );
    Ok(())
}

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
}

#[test]
fn status_closed_pipe() -> Check {
    check_pipe(cli().arg("status"), "status: running")
}

#[test]
fn action_list_closed_pipe() -> Check {
    check_pipe(cli().args(["action", "list"]), "id\tidempotency")
}

#[test]
fn empty_registry_closed_pipe() -> Check {
    check_pipe(
        cli().args(["action", "list", "--registry", "empty"]),
        "no registered actions",
    )
}

#[test]
fn action_inspect_closed_pipe() -> Check {
    check_pipe(cli().args(["action", "inspect", "1"]), "action 1\n")
}

#[test]
fn bench_run_closed_pipe() -> Check {
    check_pipe(
        cli().args(["bench-run", "../../examples/minimal.yaml"]),
        "compile: ",
    )
}

#[test]
fn compile_closed_pipe() -> Check {
    let dir = tempfile::tempdir()?;
    for (emit, label) in [("ir", "IR"), ("yaml", "YAML"), ("postcard", "postcard")] {
        let path = dir.path().join(emit);
        check_pipe(
            cli()
                .args([
                    "compile",
                    "../../examples/minimal.yaml",
                    "--emit",
                    emit,
                    "--out",
                ])
                .arg(&path),
            &format!("compiled {label} written to "),
        )?;
        check_condition!(path.metadata()?.len() > 0);
    }
    Ok(())
}
