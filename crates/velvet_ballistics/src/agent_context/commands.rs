use serde_json::{Map, Value};

pub(super) fn commands() -> Value {
    Value::Object(Map::from_iter([
        command("ai-context", run_id_db_command("AI context")),
        command(
            "status",
            serde_json::json!({"summary": "Runtime status", "flags": output_flags()}),
        ),
        command(
            "system",
            serde_json::json!({"summary": "System status", "flags": output_flags()}),
        ),
        command(
            "action",
            serde_json::json!({"summary": "Action registry", "flags": output_flags()}),
        ),
        command(
            "agent-context",
            serde_json::json!({
                "summary": "CLI schema",
                "outputs": ["json"]
            }),
        ),
        command(
            "validate",
            serde_json::json!({
                "summary": "Check",
                "positionals": ["workflow.yaml"],
                "flags": output_flags()
            }),
        ),
        command(
            "verify",
            serde_json::json!({
                "summary": "Verify",
                "positionals": ["workflow.yaml"],
                "flags": {
                    "--profile": {"type": "enum", "values": ["quick", "standard", "full"], "default": "standard"},
                    "--emit": output_emit_flag()
                }
            }),
        ),
        command(
            "explain",
            serde_json::json!({
                "summary": "Errors",
                "positionals": ["workflow.yaml"],
                "flags": output_flags()
            }),
        ),
        command(
            "compile",
            serde_json::json!({
                "summary": "Compile",
                "positionals": ["workflow.yaml"],
                "flags": {
                    "--emit": {"type": "enum", "values": ["ir", "yaml", "postcard"], "required": true},
                    "--out": {"type": "path", "required": true}
                }
            }),
        ),
        command(
            "run",
            serde_json::json!({
                "summary": "Execute",
                "positionals": ["workflow.yaml"],
                "flags": {
                    "--input-bin": {"type": "path", "required": true},
                    "--durability": {"type": "enum", "values": ["strict", "journaled", "none"], "required": true},
                    "--db": "path",
                    "--step": "u16",
                    "--step-input": "path",
                    "--emit": output_emit_flag()
                }
            }),
        ),
        command(
            "run-compiled",
            serde_json::json!({
                "summary": "Run IR",
                "positionals": ["workflow.vbir"],
                "flags": {
                    "--input-bin": {"type": "path", "required": true},
                    "--durability": {"type": "enum", "values": ["strict", "journaled", "none"], "required": true},
                    "--db": "path",
                    "--emit": output_emit_flag()
                }
            }),
        ),
        command(
            "ipc-serve",
            serde_json::json!({
                "summary": "Serve IPC",
                "flags": {"--socket": {"type": "path", "required": true}, "--db": {"type": "path", "required": true}}
            }),
        ),
        command("inspect", run_id_db_command("State")),
        command(
            "events",
            run_query_command(
                "Run log",
                serde_json::json!({
                    "--status": event_status_flag(),
                    "--limit": {"type": "i64"}
                }),
            ),
        ),
        command("replay", run_id_db_command("Replay")),
        command(
            "trace",
            run_query_command(
                "Steps",
                serde_json::json!({
                    "--step": {"type": "u16"},
                    "--action": {"type": "u16"},
                    "--status": event_status_flag(),
                    "--since-seq": {"type": "u64"},
                    "--until-seq": {"type": "u64"},
                    "--limit": {"type": "usize"}
                }),
            ),
        ),
        command(
            "retry",
            run_query_command(
                "Retry",
                serde_json::json!({"--step": {"type": "u16", "required": false}, "--from-start": {"type": "bool", "required": false}}),
            ),
        ),
        command("resume", run_id_db_command("Continue")),
        command(
            "bench-run",
            serde_json::json!({
                "summary": "Timing",
                "positionals": ["workflow.yaml"],
                "flags": output_flags()
            }),
        ),
        command(
            "doctor",
            serde_json::json!({
                "summary": "Health",
                "flags": db_output_flags()
            }),
        ),
        command("inspect-pending-ask", run_id_db_command("Ask slot/seq")),
        command(
            "list-set-aside",
            run_query_command("Set aside", serde_json::json!({"--limit": {"type": "u32"}})),
        ),
        command(
            "command-outcome",
            run_query_command(
                "Command outcome",
                serde_json::json!({"--ticket": {"type": "u64", "required": true}}),
            ),
        ),
        command(
            "events-with-stats",
            run_query_command(
                "Events with stats",
                serde_json::json!({"--from-sequence": {"type": "u64"}}),
            ),
        ),
        command(
            "answer",
            serde_json::json!({
                "summary": "Answer Ask",
                "positionals": ["run_id"],
                "flags": {"--slot": {"type": "u16", "required": true}, "--boundary-seq": {"type": "u64", "required": true}, "--value": {"type": "path", "required": true}, "--db": {"type": "path", "required": true}, "--emit": output_emit_flag()}
            }),
        ),
        command(
            "graph",
            serde_json::json!({
                "summary": "Graph",
                "positionals": ["workflow.yaml"],
                "flags": output_flags()
            }),
        ),
        command(
            "diff",
            serde_json::json!({
                "summary": "Runs",
                "positionals": ["run_a", "run_b"],
                "flags": db_output_flags(),
                "variants": {"workflow": workflow_diff_variant()}
            }),
        ),
        command("incident", run_id_db_command("Failure")),
        command(
            "cancel",
            serde_json::json!({
                "summary": "Cancel run",
                "positionals": ["run_id"],
                "flags": {"--db": {"type": "path", "required": true}, "--reason": {"type": "string"}, "--emit": output_emit_flag()}
            }),
        ),
        command(
            "submit",
            serde_json::json!({
                "summary": "Queue",
                "positionals": ["workflow.yaml"],
                "flags": {
                    "--input-bin": {"type": "path", "required": true},
                    "--db": {"type": "path", "required": true},
                    "--durability": {"type": "enum", "values": ["strict", "journaled", "none"], "required": true},
                    "--emit": output_emit_flag()
                }
            }),
        ),
        command(
            "simulate",
            serde_json::json!({
                "summary": "Dry run",
                "positionals": ["workflow.yaml"],
                "flags": output_flags()
            }),
        ),
    ]))
}

fn command(name: &str, value: Value) -> (String, Value) {
    (name.to_owned(), value)
}

fn output_flags() -> Value {
    serde_json::json!({"--emit": output_emit_flag()})
}

fn workflow_diff_variant() -> Value {
    serde_json::json!({
        "summary": "Workflows",
        "positionals": ["workflow.yaml"],
        "flags": {
            "--against": {"type": "path", "baseline": true},
            "--db": {"type": "path", "baseline": true},
            "--emit": output_emit_flag()
        },
        "mutually_exclusive": [["--against", "--db"]],
        "requires_one_of": ["--against", "--db"],
        "exit_codes": {"0": "no semantic changes", "1": "semantic changes detected", "2": "error"}
    })
}

fn db_output_flags() -> Value {
    serde_json::json!({"--db": "path!", "--emit": output_emit_flag()})
}

fn output_emit_flag() -> Value {
    serde_json::json!("text|yaml|postcard")
}

fn run_id_db_command(summary: &str) -> Value {
    serde_json::json!({
        "summary": summary,
        "positionals": ["run_id"],
        "flags": db_output_flags()
    })
}

fn run_query_command(summary: &str, extra_flags: Value) -> Value {
    let mut command = run_id_db_command(summary);
    if let (Some(flags), Value::Object(extra)) = (command.get_mut("flags"), extra_flags)
        && let Some(flags) = flags.as_object_mut()
    {
        flags.extend(extra);
    }
    command
}

fn event_status_flag() -> Value {
    serde_json::json!({
        "type": "enum",
        "values": ["pending", "active", "waiting_answer", "cancelled", "completed", "failed"]
    })
}
