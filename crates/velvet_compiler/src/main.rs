#![forbid(unsafe_code)]
use std::io::{Read, Write};
use velvet_compiler::{Check, compile, flow, need, verify};

fn read(path: &str, limit: u64) -> Check<Vec<u8>> {
    let file = std::fs::File::open(path).map_err(|_| "E_OPEN")?;
    let mut data = Vec::new();
    file.take(limit.checked_add(1).ok_or("E_SIZE")?)
        .read_to_end(&mut data)
        .map_err(|_| "E_READ")?;
    need(
        !data.is_empty() && u64::try_from(data.len()).is_ok_and(|n| n <= limit),
        "E_SIZE",
    )?;
    Ok(data)
}
fn text(path: &str, n: u64) -> Check<String> {
    String::from_utf8(read(path, n)?).map_err(|_| "E_UTF8")
}
fn run() -> Check<Vec<u8>> {
    let args: Vec<_> = std::env::args_os()
        .skip(1)
        .take(8)
        .map(|a| a.into_string().map_err(|_| "E_PATH"))
        .collect::<Check<_>>()?;
    let [op, path, tail @ ..] = args.as_slice() else {
        return Err("E_USAGE");
    };
    need(path.ends_with(".vl"), "E_PATH")?;
    if op == "structural" && tail.is_empty() {
        let raw = read(path, 1_048_576)?;
        velvet_compiler::structural::check(std::str::from_utf8(&raw).map_err(|_| "E_SYNTAX")?)?;
        return Ok(b"PASS\n".to_vec());
    }
    let src = text(path, 1_048_576)?;
    if op == "expand" && tail.is_empty() {
        return Ok(flow::expand(&src)?.into_bytes());
    }
    let [policy, other @ ..] = tail else {
        return Err("E_USAGE");
    };
    let host = text(policy, 4_194_304)?;
    if matches!(op.as_str(), "audit" | "audit-check") {
        return audit(op, &src, &host, other);
    }
    match (op.as_str(), other) {
        ("public", [labels, adapters]) => {
            let count = velvet_compiler::privacy::public(
                &src,
                &host,
                &text(labels, 4_194_304)?,
                &text(adapters, 4_194_304)?,
            )?;
            return Ok(format!("checked_transitions={count}\n").into_bytes());
        }
        ("induction", []) => return Ok(flow::counters(&src, &host)?.wire),
        ("induction-smt", []) => return Ok(flow::counters(&src, &host)?.proof.smt()?.into_bytes()),
        ("induction-check", [file]) => {
            flow::verify_counters(&src, &host, &read(file, 16_777_216)?)?;
            return Ok(b"verified counter invariants\n".to_vec());
        }
        _ => {}
    }
    if let ("privacy", [file]) = (op.as_str(), other) {
        let mask = velvet_compiler::privacy::check(&src, &host, &text(file, 4_194_304)?)?;
        return Ok(format!("required_mask={mask}\n").into_bytes());
    }
    if op.starts_with("envelope") {
        return envelope(op, &src, &host, other);
    }
    if let ("verify", [file]) = (op.as_str(), other) {
        verify(&src, &host, &read(file, 33_554_432)?)?;
        return Ok(b"verified static evidence only\n".to_vec());
    }
    need(other.is_empty(), "E_USAGE")?;
    artifact(op, compile(&src, &host)?)
}
fn artifact(op: &str, a: velvet_compiler::Evidence) -> Check<Vec<u8>> {
    let c = a.cost;
    match op {
        "plan" => a.proof.stages(),
        "prove" => Ok(a.bytes().to_vec()),
        "affine" => a.proof.affine(),
        "goals" => a.proof.goals(),
        "smt" => Ok(a.proof.smt()?.into_bytes()),
        "explain" => Ok(format!(
            "work={} lanes={} space={} sends={} goals={} fuel_left={}\n",
            c.work,
            c.lanes,
            c.space,
            c.sends,
            a.proof.count(),
            a.proof.fuel()
        )
        .into_bytes()),
        _ => Err("E_USAGE"),
    }
}
fn main() -> std::process::ExitCode {
    let result = run().and_then(|v| {
        std::io::stdout()
            .lock()
            .write_all(&v)
            .map_err(|_| "E_WRITE")
    });
    if let Err(code) = result {
        eprintln!("{code}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

fn envelope(op: &str, src: &str, host: &str, tail: &[String]) -> Check<Vec<u8>> {
    let [file, other @ ..] = tail else {
        return Err("E_USAGE");
    };
    let e = velvet_compiler::platform::assure(src, host, &text(file, 4_194_304)?)?;
    match (op, other) {
        ("envelope", []) => Ok(e.bytes),
        ("envelope-smt", []) => Ok(e.proof.smt()?.into_bytes()),
        ("envelope-check", [cert]) => {
            need(read(cert, 33_554_432)? == e.bytes, "E_EVIDENCE")?;
            Ok(format!(
                "memory={} journal={} elapsed_us={}\n",
                e.memory, e.journal, e.elapsed_us
            )
            .into_bytes())
        }
        _ => Err("E_USAGE"),
    }
}

fn audit(op: &str, source: &str, host: &str, files: &[String]) -> Check<Vec<u8>> {
    let [labels, relation, prices, tail @ ..] = files else {
        return Err("E_USAGE");
    };
    let request = velvet_compiler::audit::Request {
        source,
        host,
        labels: &text(labels, 4_194_304)?,
        relation: &text(relation, 4_194_304)?,
        prices: &text(prices, 4_194_304)?,
    };
    match (op, tail) {
        ("audit", []) => request.prove(),
        ("audit-check", [cert]) => {
            request.verify(&read(cert, 33_554_432)?)?;
            Ok(b"verified static audit only\n".to_vec())
        }
        _ => Err("E_USAGE"),
    }
}
