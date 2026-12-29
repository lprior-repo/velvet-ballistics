//! VB-238: canonical controls belong to the action, not legacy wrapper nodes.
#![forbid(unsafe_code)]

use vb_compile::{CompileError, compile_workflow};
use vb_core::{CompiledNodeKind as K, CompiledWorkflow, StepIdx};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const LOOPS: [&str; 3] = [
    "repeat:\n      max_attempts: 2",
    "for_each:\n      variable: entry\n      input: '$input.items'",
    "collect:\n      variable: entry\n      source: '$input.items'\n      pages: 1\n      items: 2",
];

fn source(control: &str) -> String {
    format!(
        r#"version: velvet-ballistics/v1
name: loop_routes
when: {{manual: {{}}}}
inputs: {{items: {{is: list, of: number, max: 2}}}}
steps:
  - id: outer
    {control}
      steps:
        - id: work
          try_again: {{max_attempts: 2, delay: '25ms'}}
          on_error: {{handler: recovered}}
          do: {{action: '0', input: '$input.items'}}
        - id: recovered
          set: {{output: fallback, value: '7'}}
  - id: done
    finish: {{result: '$step.outer'}}
"#
    )
}

#[test]
fn loop_actions_own_retry_and_direct_error_routes() -> TestResult {
    for control in LOOPS {
        let plan = compile_workflow(source(control).as_bytes())?;
        for id in (0..plan.node_count()).map(StepIdx::new) {
            let node = plan.node(id).ok_or("missing node")?;
            if matches!(node.kind, K::RetryCheck { .. } | K::ErrorHandler { .. }) {
                return Err(format!("{control}: legacy wrapper at {id:?}").into());
            }
        }
        check_route(&plan)?;
    }
    Ok(())
}

fn check_route(plan: &CompiledWorkflow) -> TestResult {
    let region = (0..plan.node_count())
        .find_map(|i| plan.loop_region(StepIdx::new(i)))
        .ok_or("missing loop")?;
    let work = plan.node(region.body()).ok_or("missing body")?;
    let policy = work.retry.ok_or("missing retry")?;
    if !matches!(work.kind, K::Do { .. }) || (policy.max_attempts, policy.delay_ms) != (2, 25) {
        return Err(format!("unexpected action {work:?}").into());
    }
    let target = work.routing.error.handler().ok_or("missing handler")?;
    let handler = plan.node(target).ok_or("missing target")?;
    if !(work.id < target && target < region.control())
        || handler.retry.is_some()
        || plan.step_name(target) != Some("recovered")
    {
        return Err(format!("misrouted recovery {handler:?}").into());
    }
    Ok(())
}

#[test]
fn loop_controls_refuse_non_action_retry() -> TestResult {
    for control in LOOPS {
        let yaml = source(control);
        let invalid = yaml.replace(
            "do: {action: '0', input: '$input.items'}",
            "set: {output: value, value: '1'}",
        );
        let Err(errors) = compile_workflow(invalid.as_bytes()) else {
            return Err(format!("{control}: accepted non-action retry").into());
        };
        if !matches!(errors.0.first(), Some(CompileError::UnsupportedStepControlField {field, ..}) if field.as_ref() == "try_again")
        {
            return Err(format!("{control}: wrong retry refusal {errors:?}").into());
        }
    }
    Ok(())
}

#[test]
fn loop_controls_refuse_self_handler() -> TestResult {
    for control in LOOPS {
        let cycle = source(control).replace("handler: recovered", "handler: work");
        let Err(errors) = compile_workflow(cycle.as_bytes()) else {
            return Err(format!("{control}: accepted handler cycle").into());
        };
        if !matches!(
            errors.0.first(),
            Some(CompileError::StepFieldShape {
                field: "control target",
                ..
            })
        ) {
            return Err(format!("{control}: wrong handler refusal {errors:?}").into());
        }
    }
    Ok(())
}
