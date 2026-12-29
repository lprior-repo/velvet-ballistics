//! Validate the fixture's WAL prefix and the ordering of observed sync requests.
#![forbid(unsafe_code)]

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::process::ExitCode;

const TRAILER: &[u8] = b"FJL\x03";

fn payload_len(data: &[u8], prefix: &[u8]) -> Result<usize, String> {
    let len = data
        .iter()
        .rposition(|byte| *byte != 0)
        .and_then(|last| last.checked_add(1))
        .unwrap_or_default();
    if prefix.ends_with(TRAILER)
        && data.starts_with(prefix)
        && prefix.len() < len
        && len < 32_768
        && data
            .get(..len)
            .is_some_and(|payload| payload.ends_with(TRAILER))
    {
        Ok(len)
    } else {
        Err("Expected one durable prefix followed by a buffered WAL batch".into())
    }
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}

// Match a complete strace -f -yy line, including a numeric PID and fd.
// Unfinished, resumed and failed syscalls on the WAL must fail closed.
fn syscall<'a>(line: &'a str, descriptor: &str) -> Option<(&'a str, &'a str)> {
    let (pid, call) = line.trim_end().split_once(char::is_whitespace)?;
    let (op, args) = call.trim_start().split_once('(')?;
    let (fd, rest) = args.split_once(descriptor)?;
    let (remaining_args, status) = rest.rsplit_once(')')?;
    if matches!(op, "fsync" | "fdatasync") && !remaining_args.is_empty() {
        return None;
    }
    let result = status.trim_start().strip_prefix("= ")?;
    (digits(pid)
        && digits(fd)
        && digits(result)
        && status.starts_with(char::is_whitespace)
        && matches!(op, "write" | "writev" | "fsync" | "fdatasync"))
    .then_some((op, result))
}

fn check_trace(
    mut trace: impl BufRead,
    descriptor: &str,
    prefix: usize,
    total: usize,
) -> Result<String, String> {
    let mut written = 0_usize;
    let mut synced = false;
    let mut line = String::new();
    loop {
        line.clear();
        if trace.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
            break;
        }
        if !line.contains(descriptor) {
            continue;
        }
        let invalid = || format!("Failed or incomplete WAL syscall: {line}");
        let (op, result) = syscall(&line, descriptor).ok_or_else(invalid)?;
        if matches!(op, "write" | "writev") {
            let bytes = result.parse::<usize>().map_err(|_| invalid())?;
            written = written.checked_add(bytes).ok_or_else(invalid)?;
        } else if written > prefix {
            return Err("The buffered batch was synced unexpectedly".into());
        } else if op == "fsync" && result == "0" && written == prefix {
            synced = true;
        }
    }
    if written != total || !synced {
        let flag = if synced { "True" } else { "False" };
        return Err(format!(
            "Expected successful fsync at byte {prefix} before the buffered batch, observed {written}/{total} WAL bytes, synced={flag}"
        ));
    }
    let buffered = written.checked_sub(prefix).ok_or("Invalid WAL length")?;
    Ok(format!(
        "WAL fsync confirmed after {prefix} bytes, before {buffered} buffered bytes"
    ))
}

fn run() -> Result<String, Box<dyn std::error::Error>> {
    let wal = fs::canonicalize("journal/0.jnl")?;
    let prefix = fs::read("synced-prefix")?;
    let mut data = Vec::new();
    File::open(&wal)?.take(65_536).read_to_end(&mut data)?;
    let total = payload_len(&data, &prefix)?;
    let descriptor = format!("<{}>", wal.display());
    let trace = BufReader::new(File::open("trace")?);
    Ok(check_trace(trace, &descriptor, prefix.len(), total)?)
}

fn main() -> ExitCode {
    match run() {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEFORE: &str = "1 fsync(7</wal>) = 0\n2 write(7</wal>, \"x\", 12) = 5\n";
    const SYNC: &str = "1  fsync(7</wal>)   = 0\n";
    const AFTER: &str = "2 writev(7</wal>, [], 8) = 6\n";

    fn inspect(middle: &str, tail: &str) -> Result<String, String> {
        let lines = format!("1 write(1</other>, \"x\", 1) = 1\n{BEFORE}{middle}{AFTER}{tail}");
        check_trace(lines.as_bytes(), "</wal>", 5, 11)
    }

    #[test]
    fn counts_returned_bytes_and_ignores_creation_sync() {
        assert_eq!(
            inspect(SYNC, ""),
            Ok("WAL fsync confirmed after 5 bytes, before 6 buffered bytes".into())
        );
        for missing in ["", "3 fdatasync(7</wal>) = 0\n", "3 fsync(7</wal>) = 1\n"] {
            assert_eq!(inspect(missing, ""), Err("Expected successful fsync at byte 5 before the buffered batch, observed 11/11 WAL bytes, synced=False".into()));
        }
    }

    #[test]
    fn rejects_late_sync_and_byte_count_mismatch() {
        for late in [SYNC, "2 fdatasync(7</wal>) = 0\n"] {
            assert_eq!(
                inspect(SYNC, late),
                Err("The buffered batch was synced unexpectedly".into())
            );
        }
        assert_eq!(inspect(SYNC, AFTER), Err("Expected successful fsync at byte 5 before the buffered batch, observed 17/11 WAL bytes, synced=True".into()));
    }

    #[test]
    fn malformed_sync_cannot_certify_the_prefix() {
        for bad in ["1 fsync(7</wal>, 9) = 0\n", "1 fsync(7</wal>)) = 0\n"] {
            assert_eq!(
                inspect(bad, ""),
                Err(format!("Failed or incomplete WAL syscall: {bad}"))
            );
        }
    }

    #[test]
    fn rejects_failed_or_incomplete_calls() {
        for bad in [
            "1 fsync(7</wal>) = -1 EIO\n",
            "2 write(7</wal>, <unfinished ...>\n",
            "2 read(7</wal>) = 1\n",
            "2 fsync(x</wal>) = 0\n",
            "fsync(7</wal>) = 0\n",
        ] {
            assert_eq!(
                inspect(SYNC, bad),
                Err(format!("Failed or incomplete WAL syscall: {bad}"))
            );
        }
    }

    #[test]
    fn checks_both_trailers_and_payload_bound() {
        let data = b"aFJL\x03bFJL\x03\0\0";
        let prefix = b"aFJL\x03";
        assert_eq!(payload_len(data, prefix), Ok(10));
        let mut large = vec![1; 32_759];
        large.splice(..prefix.len(), prefix.iter().copied());
        large.extend_from_slice(TRAILER);
        assert_eq!(payload_len(&large, prefix), Ok(32_763));
        large.extend_from_slice(b"bFJL\x03");
        for (wal, start) in [
            (data.as_slice(), b"a".as_slice()),
            (data, b"cFJL\x03"),
            (prefix, prefix),
            (b"aFJL\x03bad", prefix),
            (&large, prefix),
        ] {
            assert_eq!(
                payload_len(wal, start),
                Err("Expected one durable prefix followed by a buffered WAL batch".into())
            );
        }
    }
}
