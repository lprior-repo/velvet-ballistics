use super::Failure;
use super::args::{Command, CrashPoint, CrashSelection, Suite, Workflow};
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command as Process;

const WORKSPACE_TESTS: &str = "velvet-ballistics-workspace-tests";

const SUPPORTED_CRASH_POINTS: &[(Workflow, &[CrashPoint])] = &[
    (Workflow::Minimal, &[CrashPoint::Dispatch]),
    (
        Workflow::IssueTriage,
        &[
            CrashPoint::ActionScheduled,
            CrashPoint::ActionCompletedBeforeSlotWrite,
        ],
    ),
];

pub(crate) struct Selector {
    package: &'static str,
    binary: Option<&'static str>,
    tests: &'static [&'static str],
}

pub(crate) struct Plan {
    pub(crate) label: String,
    selectors: Vec<&'static Selector>,
}

const IR_GENERATED: &[Selector] = &[Selector {
    package: "vb_expr",
    binary: None,
    tests: &[
        "expr_bytecode::bytecode_ast_equiv_tests::bytecode_vs_ast",
        "expr_bytecode::bytecode_ast_equiv_tests::bytecode_vs_ast_anchored_values",
        "expr_bytecode::bytecode_ast_equiv_tests::bytecode_vs_ast_error_shapes",
        "expr_bytecode::bytecode_ast_equiv_tests::bytecode_vs_ast_proptest",
    ],
}];

const REPLAY: &[Selector] = &[
    Selector {
        package: WORKSPACE_TESTS,
        binary: Some("quality_labs_replay"),
        tests: &[
            "snapshot_tail_replay_equals_full_journal_suffix_at_every_cut",
            "snapshot_tail_starting_past_watermark_gap_fails_closed",
            "fjall_reopened_snapshot_cut_plus_tail_rebuilds_full_journal_frame_seeds",
        ],
    },
    Selector {
        package: WORKSPACE_TESTS,
        binary: Some("recovery_watermark_tests"),
        tests: &[
            "watermark_full_journal_vs_snapshot_tail_parity",
            "proptest_watermark_parity_full_vs_snapshot_tail",
        ],
    },
];

const API_IPC: &[Selector] = &[Selector {
    package: WORKSPACE_TESTS,
    binary: Some("quality_labs_api_ipc"),
    tests: &[
        "direct_api_and_socket_ipc_produce_identical_typed_traces",
        "direct_api_and_in_process_dispatch_agree_on_list_events_suffixes",
        "direct_api_and_ipc_both_refuse_list_events_for_unknown_run",
    ],
}];

const YAML_EVENTS: &[Selector] = &[Selector {
    package: WORKSPACE_TESTS,
    binary: Some("quality_labs_yaml"),
    tests: &[
        "handwritten_corpus_block_flow_multidoc_and_scalar_styles",
        "generated_flow_documents_produce_identical_event_streams",
        "generated_plain_scalar_documents_produce_identical_event_streams",
    ],
}];

const STRICT_SIM: &[Selector] = &[Selector {
    package: WORKSPACE_TESTS,
    binary: Some("quality_labs_strict_sim"),
    tests: &[
        "strict_reopened_events_equal_simulated_events_at_every_prefix",
        "strict_reopened_recovery_equals_simulated_recovery_at_full_journal",
        "strict_prefix_recovery_equals_simulated_prefix_recovery_at_every_cut",
    ],
}];

const CRASH_LABS: &[(Workflow, CrashPoint, &[Selector])] = &[
    (
        Workflow::Minimal,
        CrashPoint::Dispatch,
        &[Selector {
            package: WORKSPACE_TESTS,
            binary: Some("quality_labs_crash"),
            tests: &["minimal_action_dispatch"],
        }],
    ),
    (
        Workflow::IssueTriage,
        CrashPoint::ActionScheduled,
        &[Selector {
            package: WORKSPACE_TESTS,
            binary: Some("quality_labs_crash"),
            tests: &["issue_triage_action_scheduled"],
        }],
    ),
    (
        Workflow::IssueTriage,
        CrashPoint::ActionCompletedBeforeSlotWrite,
        &[Selector {
            package: WORKSPACE_TESTS,
            binary: Some("quality_labs_crash"),
            tests: &["issue_triage_action_completed_before_slot_write"],
        }],
    ),
];

fn unsupported(detail: String) -> Failure {
    Failure::Unsupported(format!(
        "{detail}; no real fixture or pair exists, refusing to run"
    ))
}

pub(crate) fn build(command: &Command) -> Result<Plan, Failure> {
    match command {
        Command::DiffTest(suite) => {
            let selectors: &[Selector] = match suite {
                Suite::IrGenerated => IR_GENERATED,
                Suite::Replay => REPLAY,
                Suite::ApiIpc => API_IPC,
                Suite::YamlEvents => YAML_EVENTS,
                Suite::StrictSimulated => STRICT_SIM,
            };
            Ok(Plan {
                label: format!("diff-test --suite {}", suite.name()),
                selectors: selectors.iter().collect(),
            })
        }
        Command::ReplayLab => Ok(Plan {
            label: "replay-lab".to_owned(),
            selectors: REPLAY.iter().collect(),
        }),
        Command::CrashLab {
            workflow,
            selection,
        } => crash_plan(*workflow, *selection),
    }
}

fn crash_plan(workflow: Workflow, selection: CrashSelection) -> Result<Plan, Failure> {
    let rows: Vec<_> = CRASH_LABS
        .iter()
        .filter(|row| row.0 == workflow && selection.admits(row.1))
        .collect();
    validate_crash_rows(workflow, selection, &rows)?;
    if rows.is_empty() {
        let point = match selection {
            CrashSelection::All => "--all-crash-points".to_owned(),
            CrashSelection::At(point) => format!("--crash-at {}", point.name()),
        };
        return Err(unsupported(format!(
            "crash-lab workflow `{}` with {point}",
            workflow.name()
        )));
    }
    let label = match selection {
        CrashSelection::All => format!(
            "crash-lab --workflow {} --all-crash-points",
            workflow.name()
        ),
        CrashSelection::At(point) => format!(
            "crash-lab --workflow {} --crash-at {}",
            workflow.name(),
            point.name()
        ),
    };
    Ok(Plan {
        label,
        selectors: rows.iter().flat_map(|row| row.2.iter()).collect(),
    })
}

fn validate_crash_rows(
    workflow: Workflow,
    selection: CrashSelection,
    rows: &[&(Workflow, CrashPoint, &[Selector])],
) -> Result<(), Failure> {
    if selection != CrashSelection::All {
        return Ok(());
    }
    let expected = SUPPORTED_CRASH_POINTS
        .iter()
        .find(|(candidate, _)| *candidate == workflow)
        .map_or(&[][..], |(_, points)| *points);
    let actual: Vec<_> = rows.iter().map(|row| row.1).collect();
    if actual.as_slice() != expected {
        return Err(unsupported(format!(
            "crash-lab workflow `{}` is missing crash-point coverage",
            workflow.name()
        )));
    }
    Ok(())
}

fn expression(selectors: &[&'static Selector]) -> String {
    selectors
        .iter()
        .map(|selector| {
            let tests = selector
                .tests
                .iter()
                .map(|test| format!("test(={test})"))
                .collect::<Vec<_>>()
                .join(" | ");
            match selector.binary {
                Some(binary) => format!(
                    "(package(={}) & binary(={binary}) & ({tests}))",
                    selector.package
                ),
                None => format!("(package(={}) & ({tests}))", selector.package),
            }
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

pub(crate) struct Outcome {
    pub(crate) filter: String,
    pub(crate) packages: Vec<&'static str>,
    pub(crate) exit: Option<i32>,
}

pub(crate) fn execute(root: &Path, plan: &Plan) -> Result<Outcome, Failure> {
    if !root.join("Cargo.toml").is_file() {
        return Err(Failure::Usage(
            "run from the repository root: Cargo.toml not found".to_owned(),
        ));
    }
    let packages: Vec<&'static str> = plan
        .selectors
        .iter()
        .map(|selector| selector.package)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let filter = expression(&plan.selectors);
    let mut executed = 0usize;
    let mut exit = Some(0);
    for selector in &plan.selectors {
        for test in selector.tests {
            let status = run_test(root, selector, test)?;
            if !status.success() {
                if status.code() == Some(4) {
                    return Err(unsupported(format!(
                        "quality-labs test `{test}` was not found"
                    )));
                }
                exit = status.code();
                break;
            }
            executed = executed
                .checked_add(1)
                .ok_or_else(|| Failure::Usage("test count overflow".to_owned()))?;
        }
        if exit != Some(0) {
            break;
        }
    }
    let expected = plan
        .selectors
        .iter()
        .try_fold(0usize, |count, selector| {
            count.checked_add(selector.tests.len())
        })
        .ok_or_else(|| Failure::Usage("selector count overflow".to_owned()))?;
    if exit == Some(0) && executed != expected {
        return Err(Failure::Unsupported(format!(
            "quality-labs executed {executed} tests, expected {expected}"
        )));
    }
    Ok(Outcome {
        filter,
        packages,
        exit,
    })
}

fn run_test(
    root: &Path,
    selector: &Selector,
    test: &str,
) -> Result<std::process::ExitStatus, Failure> {
    let mut process = Process::new("cargo");
    process.current_dir(root).args([
        "nextest",
        "run",
        "--no-fail-fast",
        "--no-tests=fail",
        "-p",
        selector.package,
    ]);
    if let Some(binary) = selector.binary {
        process.args(["--test", binary]);
    } else {
        process.arg("--lib");
    }
    let expression = format!("test(={test})");
    Ok(process.args(["-E", expression.as_str()]).status()?)
}
