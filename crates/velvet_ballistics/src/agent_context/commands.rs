use crate::command_registry::Verb;
use serde_json::Value;

pub(super) fn commands() -> Value {
    Value::Object(
        Verb::entries()
            .map(|(verb, name)| (name.to_owned(), describe(verb)))
            .collect(),
    )
}

fn describe(verb: Verb) -> Value {
    match verb {
        Verb::Help => serde_json::json!({"summary":"Usage"}),
        Verb::Version => serde_json::json!({"summary":"Version"}),
        Verb::AgentContext => serde_json::json!({
            "summary": "CLI schema",
            "outputs": ["json"], "flags":{"--deliver":"stdout|file:<absolute-path>"}
        }),
        Verb::AiContext => run_id_db_command("AI context"),
        Verb::Status => {
            serde_json::json!({"summary":"Status","flags":{"--emit":output_emit_flag(),"--active-runs":"usize","--queue-depth":"usize","--trace-dropped":"u64"}})
        }
        Verb::System => {
            serde_json::json!({"summary":"System","positionals":["status"],"flags":{"--emit":"text|yaml","--profile":"quick|standard|full","--server":"none"}})
        }
        Verb::Action => {
            serde_json::json!({"summary":"Actions","positionals":["list|inspect <action>"],"flags":{"--emit":output_emit_flag(),"--registry":"registered|empty|uninitialized"}})
        }
        Verb::Validate => serde_json::json!({
            "summary": "Check",
            "positionals": ["workflow.yaml"],
            "flags": output_flags()
        }),
        Verb::Verify => serde_json::json!({
            "summary": "Verify",
            "positionals": ["workflow.yaml"],
            "flags": {
                "--profile": {"type":"enum","values":["quick","standard","full"],"default":"standard"},
                "--emit": output_emit_flag()
            }
        }),
        Verb::Explain => serde_json::json!({
            "summary": "Errors",
            "positionals": ["workflow.yaml"],
            "flags": output_flags()
        }),
        Verb::Compile => serde_json::json!({
            "summary": "Compile",
            "positionals": ["workflow.yaml"],
            "flags": {
                "--emit": {"type": "enum", "values": ["ir", "yaml", "postcard"], "required": true},
                "--out": "path!"
            }
        }),
        Verb::Run => serde_json::json!({
            "summary": "Execute",
            "positionals": ["workflow.yaml"],
            "flags": {
                "--input-bin": {"type": "path", "required": true},
                "--durability": "strict|journaled|none!",
                "--db": "path",
                "--step": "u16",
                "--step-input": "path",
                "--emit": output_emit_flag()
            }
        }),
        Verb::RunCompiled => serde_json::json!({
            "summary": "Run IR",
            "positionals": ["workflow.vbir"],
            "flags": {
                "--input-bin": "path!",
                "--durability": "strict|journaled|none!",
                "--db": "path",
                "--emit": output_emit_flag()
            }
        }),
        Verb::IpcServe => serde_json::json!({
            "summary": "IPC",
            "flags": {"--checkpoint-every-rows":"u64","--checkpoint-max-bytes":"1..=1048576","--checkpoint-mode":"shadow|on","--socket": {"type": "path", "required": true}, "--db": {"type": "path", "required": true}}
        }),
        Verb::Inspect => run_id_db_command("State"),
        Verb::Events => run_query_command(
            "Run log",
            serde_json::json!({
                "--status": event_status_flag(),
                "--limit": {"type":"i64"}
            }),
        ),
        Verb::Replay => run_id_db_command("Replay"),
        Verb::Trace => run_query_command(
            "Steps",
            serde_json::json!({
                "--step": {"type":"u16"},
                "--action": {"type":"u16"},
                "--status": event_status_flag(),
                "--since-seq": {"type":"u64"},
                "--until-seq": {"type":"u64"},
                "--limit": {"type":"usize"}
            }),
        ),
        Verb::Retry => run_query_command(
            "Retry",
            serde_json::json!({"--step": {"type":"u16","required":false}, "--from-start": "bool"}),
        ),
        Verb::Resume => run_id_db_command("Continue"),
        Verb::BenchRun => serde_json::json!({
            "summary": "Timing",
            "positionals": ["workflow.yaml"],
            "flags": output_flags()
        }),
        Verb::Doctor => serde_json::json!({
            "summary": "Health",
            "flags": serde_json::json!({"--db":"path","--emit":output_emit_flag()})
        }),
        Verb::InspectPendingAsk => {
            run_query_command("Ask slot/seq", serde_json::json!({"--socket":"path"}))
        }
        Verb::ListSetAside => run_query_command("Set aside", serde_json::json!({"--limit": "u32"})),
        Verb::CommandOutcome => {
            run_query_command("Outcome", serde_json::json!({"--ticket": "u64!"}))
        }
        Verb::EventsWithStats => {
            run_query_command("Log stats", serde_json::json!({"--from-sequence": "u64"}))
        }
        Verb::Answer => serde_json::json!({
            "summary": "Answer Ask",
            "positionals": ["run_id"],
            "flags": {"--socket":"path","--slot": {"type": "u16", "required": true}, "--boundary-seq": {"type": "u64", "required": true}, "--value": {"type": "path", "required": true}, "--db": {"type": "path", "required": true}, "--emit": output_emit_flag()}
        }),
        Verb::Graph => serde_json::json!({
            "summary": "Graph",
            "positionals": ["workflow.yaml"],
            "flags": output_flags()
        }),
        Verb::Diff => serde_json::json!({
            "summary": "Runs",
            "positionals": ["run_a", "run_b"],
            "flags": db_output_flags(),
            "variants": {"workflow": workflow_diff_variant()}
        }),
        Verb::Incident => run_id_db_command("Failure"),
        Verb::Submit => serde_json::json!({
            "summary": "Queue",
            "positionals": ["workflow.yaml"],
            "flags": {
                "--input-bin": "path!",
                "--db": "path!",
                "--durability": {"type": "enum", "values": ["strict", "journaled", "none"], "required": true},
                "--emit": output_emit_flag()
            }
        }),
        Verb::Simulate => serde_json::json!({
            "summary": "Dry run",
            "positionals": ["workflow.yaml"],
            "flags": output_flags()
        }),
        Verb::Cancel => run_query_command(
            "Cancel",
            serde_json::json!({"--socket":"path","--reason":"string"}),
        ),
        Verb::Kill => run_id_db_command("Kill"),
        Verb::RunFlow => serde_json::json!({
            "summary": "Run Flow",
            "positionals": ["workflow.vl"],
            "flags": {
                "--contract": "path!",
                "--input": "path!",
                "--db": "path!",
                "--emit": output_emit_flag()
            }
        }),
    }
}

fn output_flags() -> Value {
    serde_json::json!({"--emit": output_emit_flag()})
}

fn workflow_diff_variant() -> Value {
    serde_json::json!({
        "summary": "Workflows",
        "positionals": ["workflow.yaml"],
        "flags": {
            "--against": "path",
            "--db": "path",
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
    serde_json::json!({"type":"enum","values":["pending","active","waiting_answer","cancelled","completed","failed"]})
}
