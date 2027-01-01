#![forbid(
    unsafe_code,
    unused_must_use,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used
)]
#![deny(clippy::pedantic)]
use std::io::{Read, Write};
use vb_compile::vl::{SOURCE_BYTES, compile};
mod batch;
type Check<T> = Result<T, String>;
fn load(mut input: impl Read, bytes: &mut [u8; SOURCE_BYTES + 1]) -> Check<&str> {
    let mut size = 0;
    // One extra byte distinguishes a full frame from a truncated oversized one.
    for _ in 0..=SOURCE_BYTES {
        let tail = bytes.get_mut(size..).ok_or("E_SIZE")?;
        let n = input.read(tail).map_err(|_| "E_READ")?;
        if n == 0 {
            let frame = bytes.get(..size).ok_or("E_SIZE")?;
            return std::str::from_utf8(frame).map_err(|_| "E_UTF8".into());
        }
        if n > tail.len() {
            return Err("E_READ".into());
        }
        size = size.checked_add(n).ok_or("E_SIZE")?;
        if size > SOURCE_BYTES {
            return Err("E_SIZE".into());
        }
    }
    Err("E_SIZE".into())
}

fn run(mut output: impl Write) -> Check<()> {
    let mut args = std::env::args_os().skip(1);
    let command = args.next();
    let path = std::path::PathBuf::from(
        args.next()
            .ok_or("E_USAGE velvet check FILE.vl | velvet run FILE.vl ROW_OR_FILE")?,
    );
    let row = args.next();
    if args.next().is_some() || path.extension() != Some(std::ffi::OsStr::new("vl")) {
        return Err("E_ARGS".into());
    }
    let mut bytes = [0; SOURCE_BYTES + 1];
    let input = std::fs::File::open(path).map_err(|_| "E_OPEN")?;
    let text = load(input, &mut bytes)?;
    dispatch(&mut output, text, command.as_deref(), row)
}

fn dispatch(
    output: &mut impl Write,
    text: &str,
    command: Option<&std::ffi::OsStr>,
    row: Option<std::ffi::OsString>,
) -> Check<()> {
    if text.starts_with("wf name=fold ") {
        return batch::fold(output, text, command, row.as_deref());
    }
    if text.starts_with("wf name=review ") {
        return batch::emit(output, text, command, row.as_deref());
    }
    let gate = compile(text.as_bytes())?;
    emit(
        output,
        command.and_then(std::ffi::OsStr::to_str),
        row,
        &gate,
    )
}

fn emit(
    output: &mut impl Write,
    command: Option<&str>,
    row: Option<std::ffi::OsString>,
    gate: &vb_compile::vl::Gate,
) -> Check<()> {
    match (command, row) {
        (Some("run"), Some(raw)) => {
            let index = raw
                .to_str()
                .and_then(|s| s.parse::<u8>().ok())
                .ok_or("E_ROW")?;
            let value = gate.decide(index).map_err(|_| "E_ROW")?;
            writeln!(output, "ok row={index} allow={value}")
        }
        (Some("check"), None) => {
            writeln!(output, "ok profile=qa1 rows=16 mask={:04x}", gate.mask())
        }
        _ => return Err("E_ARGS".into()),
    }
    .and_then(|()| output.flush())
    .map_err(|_| "E_WRITE".into())
}
fn main() -> std::process::ExitCode {
    use std::io::Write;
    if let Err(message) = run(std::io::stdout().lock()) {
        if writeln!(
            std::io::stderr().lock(),
            "E@g:3 [{}]",
            message.escape_default()
        )
        .is_err()
        {
            return std::process::ExitCode::from(2);
        }
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

#[test]
fn byte_boundaries_and_invalid_utf8() -> Check<()> {
    let mut storage = [0; SOURCE_BYTES + 1];
    for n in [0, 1, 1023, 1024] {
        let data = vec![b'x'; n];
        if load(data.as_slice(), &mut storage)?.len() != n {
            return Err("short read".into());
        }
    }
    for (data, code) in [(vec![0; 1025], "E_SIZE"), (vec![255], "E_UTF8")] {
        if load(data.as_slice(), &mut storage) != Err(code.into()) {
            return Err("wrong framing error".into());
        }
    }
    Ok(())
}
