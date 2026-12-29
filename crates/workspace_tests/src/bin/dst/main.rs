#![forbid(unsafe_code)]
pub mod clock;
mod control_binding;
mod receipts;
mod retry_journal;
mod runner;
pub mod seedplan;
mod traces;
mod waitsim;
#[path = "../dst-verus/writer.rs"]
mod writer;

use std::io::Write;
use std::{
    env,
    io::{self, Read},
    process::ExitCode,
};

const HELP: &str = "cargo dst [check|release|verify]
  check                    workspace simulations and boundary checks
  replay-controls          run exact replay rejection controls (not release evidence)
  inventory                check dispatch and replay control and journal outcomes
  handler-graph            print production handler edges and ordered operations for review
  engine-graph             print compiled node handlers and production module identities
  decoder-graph            print journal decoder stages, refusals and production identities
  body-graph               print HTTP body read requests and completion outcomes
  census                   print the production mutator census with current counts and digests
  census-claims            print the functions that each census replay must be measured to run
  census-locations         print replay, census ID and unique original fn line
  census-counts            print how many state-changing functions a measured replay covers
  release                  check with 4096 runtime and 64 workflow seeds
  verify                   release plus TLC, Veil, Kani, Flux, Verus and mutation controls
  plan WORKERS             print seed allocations as JSON
  shard WORKERS WORKER     run the selected zero-based worker's seeded tests
  verify-shards WORKERS REVISION DIR   verify collected shard results
  replay-retry FILE        compare projected RetryJournal cases with Fjall
  replay-ipc FILE          replay one recorded IPC durability trace without Turmoil
  replay-network FILE      replay recorded lifecycle deliveries without Turmoil
  schedule SEED            replay a virtual-clock ordering in the model
  example [storage]        emit a synthetic or two-run Fjall trace
  replay [WRITER]          replay a queue trace from stdin
  minimize WRITER          reduce a failing queue trace from stdin
  wait-sim-replay FILE     diagnose exact failure reproduction (nonzero)
  wait-sim-replay --fixed FILE  require repair matching the recorded expectation
  wait-sim-show FILE       validate and pretty-print a wait-sim failure trace

release and verify require a clean revision. VB_DST_ALLOW_DIRTY=1 permits
local runs on a fingerprinted dirty tree, never release evidence.

WRITER is correct (default), duplicate, competing or storage. Duplicate
and competing inject synthetic faults. Storage runs a fresh temporary
Fjall database with two runs, and only accepts storage traces. Use VB_DST_SEED, VB_DST_CASES and VB_DST_WORKFLOW_CASES
for check, plan, shard and verify-shards. Use VB_DST_WORKFLOW_SEED for an independent
workflow start when planning, sharding or verifying reports.";

fn number(value: &str) -> Result<u64, String> {
    let n: u64 = value.parse().map_err(|_| "expected unsigned decimal")?;
    if value != n.to_string() {
        return Err("expected canonical unsigned decimal".into());
    }
    Ok(n)
}

fn setting(key: &str, default: u64) -> Result<u64, String> {
    match env::var(key) {
        Ok(v) => number(&v).map_err(|e| format!("{key} {e}")),
        Err(env::VarError::NotPresent) => Ok(default),
        Err(_) => Err(format!("malformed {key}")),
    }
}

fn plan(workers: u64, release: bool, independent: bool) -> Result<seedplan::Plan, String> {
    let seed = setting("VB_DST_SEED", 0)?;
    let workflow = if independent {
        setting("VB_DST_WORKFLOW_SEED", seed)?
    } else {
        seed
    };
    let (runtime_cases, workflow_cases) = if release {
        (4096, 64)
    } else {
        (
            setting("VB_DST_CASES", 128)?,
            setting("VB_DST_WORKFLOW_CASES", 8)?,
        )
    };
    seedplan::make_plan(workers, seed, runtime_cases, workflow, workflow_cases)
}

fn trace_command(command: &str, fault: &str) -> Result<(), String> {
    let mode = match fault {
        "correct" => traces::Writer::Correct,
        "storage" => traces::Writer::Storage,
        "duplicate" => traces::Writer::Duplicate,
        "competing" => traces::Writer::Competing,
        _ => return Err("unknown writer".into()),
    };
    let mut text = String::new();
    io::stdin()
        .take(8193)
        .read_to_string(&mut text)
        .map_err(|_| "invalid trace input")?;
    let ops = traces::parse(&text, mode).map_err(|e| format!("trace {e:?}"))?;
    if command == "minimize" {
        let budget = if mode == traces::Writer::Storage {
            128
        } else {
            4096
        };
        let reduced =
            traces::minimize(&ops, mode, budget).map_err(|e| format!("reduction {e:?}"))?;
        writeln!(
            std::io::stderr().lock(),
            "{} replay attempts, {:?}",
            reduced.attempts,
            reduced.failure
        )
        .map_err(|e| e.to_string())?;
        write!(
            std::io::stdout().lock(),
            "{}",
            traces::encode(&reduced.ops, mode).map_err(|e| format!("{e:?}"))?
        )
        .map_err(|e| e.to_string())?;
    } else {
        let result = traces::replay(&ops, mode).map_err(|e| format!("replay {e:?}"))?;
        writeln!(std::io::stdout().lock(), "{result:?}").map_err(|e| e.to_string())?;
        if result.failure.is_some() {
            return Err("trace invariant failed".into());
        }
    }
    Ok(())
}

enum CampaignMode {
    Check,
    Release,
    Verify,
}

fn run(args: &[&str]) -> Result<(), String> {
    match args {
        [] | ["check"] => runner::campaign(&plan(1, false, false)?, CampaignMode::Check),
        ["replay-controls"] => runner::replay_controls(&[]),
        ["inventory"] => runner::inventory(),
        ["handler-graph"] => control_binding::print_graph(runner::root()),
        ["engine-graph"] => control_binding::print_engine(runner::root()),
        ["decoder-graph"] => control_binding::print_decoder(runner::root()),
        ["body-graph"] => control_binding::print_body(runner::root()),
        ["census"] => control_binding::print_census(runner::root()),
        ["census-claims"] => control_binding::print_census_claims(runner::root()),
        ["census-locations"] => control_binding::print_census_locations(runner::root()),
        ["census-counts"] => control_binding::print_census_counts(runner::root()),
        ["release"] => runner::campaign(&plan(1, true, false)?, CampaignMode::Release),
        ["verify"] => runner::campaign(&plan(1, true, false)?, CampaignMode::Verify),
        ["plan", workers] => {
            writeln!(
                std::io::stdout().lock(),
                "{}",
                plan(number(workers)?, false, true)?.to_json()?
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        }
        ["shard", workers, index] => {
            runner::worker(&plan(number(workers)?, false, true)?, number(index)?)
        }
        ["replay-ipc", path] => runner::replay_ipc(std::path::Path::new(path)),
        ["replay-network", path] => runner::replay_network(std::path::Path::new(path)),
        ["wait-sim-replay", path] | ["wait-sim-replay", "--fixed", path] => {
            let log = waitsim::replay(std::path::Path::new(path), args.len() == 3)?;
            write!(std::io::stdout().lock(), "{log}").map_err(|e| e.to_string())
        }
        ["wait-sim-show", path] => {
            let text = waitsim::show_file(std::path::Path::new(path))?;
            write!(std::io::stdout().lock(), "{text}").map_err(|e| e.to_string())
        }
        ["verify-shards", workers, revision, dir] => {
            let plan = plan(number(workers)?, false, true)?;
            receipts::verify(std::path::Path::new(dir), revision, &plan)?;
            writeln!(
                std::io::stdout().lock(),
                "Verified shard reports revision={revision} runtime_cases={} workflow_cases={}",
                plan.runtime.count,
                plan.workflow.count
            )
            .map_err(|e| e.to_string())
        }
        ["replay-retry", path] => retry_journal::replay(std::path::Path::new(path))
            .map_err(|e| format!("retry journal: {e}")),
        ["schedule", seed] => {
            let history = clock::scenario(number(seed)?).map_err(|e| format!("{e:?}"))?;
            writeln!(std::io::stdout().lock(), "{history:?}").map_err(|e| e.to_string())?;
            Ok(())
        }
        ["example"] | ["example", "storage"] => {
            let (ops, writer) = if args.len() == 2 {
                (traces::STORAGE_EXAMPLE, traces::Writer::Storage)
            } else {
                (traces::EXAMPLE, traces::Writer::Correct)
            };
            write!(
                std::io::stdout().lock(),
                "{}",
                traces::encode(ops, writer).map_err(|e| format!("{e:?}"))?
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        }
        ["replay"] => trace_command("replay", "correct"),
        [cmd @ ("replay" | "minimize"), mode] => trace_command(cmd, mode),
        ["--help" | "-h" | "help"] => {
            writeln!(std::io::stdout().lock(), "{HELP}").map_err(|e| e.to_string())?;
            Ok(())
        }
        _ => Err(HELP.to_string()),
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    match run(&args.iter().map(String::as_str).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            writeln!(std::io::stderr().lock(), "dst: {e}").unwrap_or_default();
            ExitCode::FAILURE
        }
    }
}
