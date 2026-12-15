//! Derive summaries from raw Criterion and profiler receipts.
use super::*;

pub fn perf(csv: &Path) -> Result<u64> {
    let text = fs::read_to_string(csv)?;
    let mut rows = text.lines().filter(|s| s.contains("instructions:u"));
    let parts: Vec<_> = rows
        .next()
        .ok_or("no instructions event")?
        .split(';')
        .map(str::trim)
        .collect();
    let [count, _, "instructions:u", _, pct, ..] = parts.as_slice() else {
        return Err("malformed perf row".into());
    };
    let count = count.parse()?;
    require(
        rows.next().is_none() && count > 0 && pct.trim_end_matches('%').parse::<f64>()? == 100.0,
        "missing or multiplexed instruction count",
    )?;
    Ok(count)
}

fn callgrind(data: &Path, log: &Path) -> Result<(u64, String)> {
    let bytes = fs::read(data)?;
    let text = String::from_utf8_lossy(&bytes);
    let field = |name: &str| -> Result<&str> {
        let mut values = text.lines().filter_map(|l| l.strip_prefix(name));
        let value = values.next().ok_or("missing Callgrind field")?;
        require(values.next().is_none(), "repeated Callgrind field")?;
        Ok(value)
    };
    require(field("events: ")? == "Ir", "expected Callgrind Ir")?;
    let total = field("totals: ")?.trim().parse::<u64>()?;
    let pid = field("pid: ")?.parse::<u32>()?;
    let prefix = format!("=={pid}==");
    let log = fs::read_to_string(log)?;
    let mut refs = log.lines().filter_map(|line| {
        let terms: Vec<_> = line.strip_prefix(&prefix)?.split_whitespace().collect();
        match terms.as_slice() {
            ["I", "refs:", n] => Some(n.replace(',', "")),
            _ => None,
        }
    });
    require(
        total > 0
            && refs.next().ok_or("no Ir receipt")?.parse::<u64>()? == total
            && refs.next().is_none(),
        "Callgrind Ir mismatch",
    )?;
    let mut receipt = format!("sha256={}\n", sha(data)?);
    for line in text.lines().filter(|l| {
        ["version:", "creator:", "events:", "summary:", "totals:"]
            .iter()
            .any(|prefix| l.starts_with(prefix))
    }) {
        receipt.push_str(line);
        receipt.push('\n');
    }
    Ok((total, receipt))
}

fn allocations(dir: &Path) -> Result<(u64, u64)> {
    let report = fs::read_to_string(dir.join("heaptrack.txt"))?;
    let count = report
        .lines()
        .find_map(|line| line.strip_prefix("calls to allocation functions:"))
        .and_then(|s| s.split_whitespace().next())
        .ok_or("missing allocation total")?
        .parse::<u64>()?;
    let (mut calls, mut bytes) = (0u64, 0u64);
    for row in fs::read_to_string(dir.join("histogram.txt"))?
        .lines()
        .filter(|line| !line.trim().is_empty())
    {
        let mut it = row.split_whitespace();
        let size = it.next().ok_or("missing size")?.parse::<u64>()?;
        let n = it.next().ok_or("missing count")?.parse::<u64>()?;
        require(it.next().is_none(), "invalid histogram")?;
        calls = calls.checked_add(n).ok_or("allocation count overflow")?;
        bytes = bytes
            .checked_add(size.checked_mul(n).ok_or("size overflow")?)
            .ok_or("total bytes overflow")?;
    }
    require(
        count > 0 && calls == count,
        "incomplete allocation histogram",
    )?;
    Ok((calls, bytes))
}

fn positive(value: &Value) -> Result<f64> {
    value
        .as_f64()
        .filter(|x| x.is_finite() && *x > 0.)
        .ok_or("missing or invalid measurement".into())
}

fn read_sample(
    dir: &Path,
    prefix: &str,
    count: usize,
    full: &mut String,
) -> Result<(f64, Vec<f64>)> {
    let path = query(
        "find",
        &[
            dir.to_str().ok_or("non UTF-8 path")?,
            "-type",
            "f",
            "-path",
            "*/new/benchmark.json",
        ],
    )?;
    require(
        path.lines().count() == 1,
        &format!("expected one result under {}", dir.display()),
    )?;
    let new = Path::new(&path)
        .parent()
        .ok_or("missing Criterion directory")?;
    let id = read_json(&new.join("benchmark.json"))?["full_id"]
        .as_str()
        .ok_or("missing full_id")?
        .to_owned();
    require(
        id.starts_with(prefix) && (full.is_empty() || *full == id),
        "benchmark or fixture mismatch",
    )?;
    let (head, digest) = id
        .rsplit_once(";fixture_digest=")
        .ok_or("no fixture digest")?;
    let (_, size) = head
        .rsplit_once(";fixture_bytes=")
        .ok_or("no fixture size")?;
    require(
        hex(digest, 64) && size.parse::<u64>()? > 0,
        "invalid fixture",
    )?;
    *full = id;
    let sample = read_json(&new.join("sample.json"))?;
    let iters = sample["iters"].as_array().ok_or("missing iters")?;
    let times = sample["times"].as_array().ok_or("missing times")?;
    require(
        iters.len() == count && times.len() == count,
        "sample size mismatch",
    )?;
    let mut values = Vec::with_capacity(count);
    for (n, t) in iters.iter().zip(times) {
        values.push(positive(t)? / positive(n)?);
    }
    let mean = positive(&read_json(&new.join("estimates.json"))?["mean"]["point_estimate"])?;
    require(
        (mean - values.iter().sum::<f64>() / count as f64).abs() <= 1e-7 * mean,
        "inconsistent Criterion mean",
    )?;
    Ok((mean, values))
}

fn ps(ns: f64) -> Result<u64> {
    let value = (ns * 1000.).round_ties_even();
    require(value > 0. && value < u64::MAX as f64, "invalid latency")?;
    Ok(value as u64)
}

pub fn report(
    dir: &Path,
    scratch: &Path,
    spec: Metric,
    meta: &Value,
    path: &str,
    simulated: bool,
    save: bool,
) -> Result<Value> {
    let (metric, group, threshold) = spec;
    let prefix = format!("{group}/{metric};");
    let mut full = String::new();
    let mut stats = json!({});
    for side in ["A", "B"] {
        let mut means = Vec::new();
        let mut values = Vec::new();
        for round in 1..=6 {
            let (mean, samples) =
                read_sample(&dir.join(format!("{side}{round}")), &prefix, 100, &mut full)?;
            means.push(mean);
            values.extend(samples);
        }
        stats["means_ns"][side] = json!(means);
        stats["mean_ps"][side] = json!(ps(means.iter().sum::<f64>() / 6.)?);
        values.sort_by(f64::total_cmp);
        for p in [50, 95, 99] {
            let rank = (values.len() * p).div_ceil(100);
            stats["percentiles_ps"][side][p.to_string()] = json!(ps(values[rank - 1])?);
        }
        let label = format!("{side}-{}", if simulated { "callgrind" } else { "perf" });
        read_sample(&dir.join(&label), &prefix, 10, &mut full)?;
        let count = if simulated {
            let (total, receipt) = callgrind(
                &scratch.join(format!("{metric}-{side}.callgrind")),
                &dir.join(format!("{label}.log")),
            )?;
            let dest = dir.join(format!("{label}.txt"));
            if save {
                fs::write(dest, receipt)?;
            } else {
                require(
                    fs::read_to_string(dest)? == receipt,
                    "changed Callgrind receipt",
                )?;
            }
            total
        } else {
            perf(&dir.join(format!("{label}.csv")))?
        };
        stats["process_instructions"][side] = json!(count);
    }
    read_sample(&dir.join("B-heap"), &prefix, 10, &mut full)?;
    let (calls, bytes) = allocations(dir)?;
    stats["full_id"] = json!(full);
    stats["heap_calls"] = json!(calls);
    stats["heap_bytes"] = json!(bytes);
    stats["trace_sha256"] = json!(sha(&trace(scratch, metric)?)?);
    let summary = dir.join("summary.json");
    if save {
        write_json(&summary, &stats)?;
    } else {
        let prior = read_json(&summary)?;
        for key in [
            "full_id",
            "means_ns",
            "mean_ps",
            "percentiles_ps",
            "process_instructions",
            "heap_calls",
            "heap_bytes",
            "trace_sha256",
        ] {
            require(
                stats[key] == prior[key],
                &format!("changed {key} in {metric}"),
            )?;
        }
    }
    let ipc = metric == "ipc_frame_decode";
    let result = &stats["mean_ps"]["B"];
    let pct = &stats["percentiles_ps"]["B"];
    let builds = &meta["builds"];
    let digest = full.rsplit_once(";fixture_digest=").ok_or("no digest")?.1;
    Ok(json!({
        "metric":metric,"instruction_source":meta["instruction_source"],
        "claim":"Interleaved single-CPU A/B. Arithmetic mean of six Criterion means per side. No speedup claim.",
        "baseline_value":stats["mean_ps"]["A"],"result_value":result,"unit":"picoseconds","threshold_percent":threshold,
        "raw_log":format!("{path}/{metric}/B1.log"),"summary":format!("{path}/{metric}/summary.json"),
        "command":meta["command"],"commit":builds["B"]["commit"],"baseline_commit":builds["A"]["commit"],
        "rustc_version":meta["rustc"],"nightly_date":"2026-04-28","cpu_model":meta["cpu_model"],
        "cpu_governor":meta["cpu_governor"],"kernel_version":meta["kernel_version"],
        "build_profile":"bench","rustflags":"-Dwarnings","benchmark_tool_version":format!("Criterion {}",builds["B"]["criterion"].as_str().ok_or("missing Criterion")?),
        "sample_count_or_instruction_count":"6 x 100 samples per side. Nearest-rank percentiles of 600 candidate sample averages. Separate whole-process instruction and heaptrack runs use 10 samples, 1s warmup, 1s measurement, 1000 resamples, including Criterion setup and harness work.",
        "input_fixture_digest":format!("blake3:{digest}"),"durability_profile":"in memory, no journal writes","mode":"ir-interpreter",
        "p50_latency":pct["50"],"p95_latency":pct["95"],"p99_latency":pct["99"],
        "instruction_count":stats["process_instructions"]["B"],"allocation_count":calls,"bytes_allocated":bytes,
        "fjall_write_latency":"not applicable, in memory",
        "direct_api_latency":if ipc {json!("not applicable, IPC decoder")}else{result.clone()},
        "ipc_latency":if ipc {result.clone()}else{json!("not applicable, engine API")}
    }))
}
