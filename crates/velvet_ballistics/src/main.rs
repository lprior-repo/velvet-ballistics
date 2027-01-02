#![forbid(unsafe_code)]

#[cfg(test)]
#[macro_use]
#[path = "../tests/support/test_assertions.rs"]
mod test_assertions;

macro_rules! outln {
    ($($arg:tt)*) => {{
        $crate::output::write_stdout_line(format_args!($($arg)*));
    }};
}

macro_rules! errln {
    ($($arg:tt)*) => {{
        $crate::output::write_stderr_line(format_args!($($arg)*));
    }};
}

macro_rules! outln_or_return {
    ($($arg:tt)*) => {{
        if let Err(error) = $crate::output::write_stdout_line_checked(format_args!($($arg)*)) {
            return $crate::output::output_error_exit(&error);
        }
    }};
}

macro_rules! emit_json_or_return {
    ($value:expr, $format:expr $(,)?) => {{
        if let Err(error) = $crate::output::json_out($value, $format) {
            return $crate::output::output_error_exit(&error);
        }
    }};
}

mod action;
mod action_specs;
mod agent_context;
mod agent_io;
mod app_impl;
mod args;
mod bench_run;
mod checkpoint_config;
mod cli_envelope;
mod cli_postcard;
mod command_registry;
mod commands_ai_context;
mod commands_diff;
mod commands_incident;
mod commands_journal;
mod commands_status;
mod commands_system_status;
mod commands_verify;
mod commands_workflow;
mod compile;
mod constants;
mod deliver_sink;
mod dispatcher;
mod doctor;
mod doctor_helpers;
mod events;
mod exit_code;
mod explain;
mod file_io;
mod graph;
mod incident_diff;
mod incident_ops;
mod inspect;
mod io_helpers;
mod ipc_queries;
mod ipc_serve;
mod output;
mod output_utils;
mod replay;
mod run;
mod run_cancel;
mod run_cancel_ops;
mod run_compiled;
mod run_compiled_runtime;
mod run_flow;
mod run_ops;
mod run_step;
mod simulate;
mod source_diagnostic;
mod step_helpers;
mod step_helpers_display;
mod submit;
mod trace;
mod validate;
mod verify;
mod workflow_diff;
mod workflow_examples;

pub(crate) use output::{OutputError, json_out, write_stdout_line, write_stdout_line_checked};

fn main() -> std::process::ExitCode {
    app_impl::run_from_env()
}
