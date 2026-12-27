#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Composite {
    Root,
    Choose,
    ForEach,
    Parallel,
    Reduce,
    Collect,
    Repeat,
    Together,
}

/// The step that fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fault {
    Expression,
    Guard,
    When,
    ForEachStart,
    ReduceStart,
    CollectLimit,
    /// A step inside a nested loop whose handler lies behind the loop.
    LoopLeaf,
    /// A step inside a branch whose handler lies behind the join.
    BranchLeaf,
    Ask,
    Wait,
}

/// A chained handler fails too, and its own handler recovers the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Handler {
    Plain,
    Chained,
}

/// What the run waits for once the failure is handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum After {
    Nothing,
    Ask,
    TimedWait,
    Action,
    DelayedRetry,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Case {
    pub(crate) composite: Composite,
    pub(crate) fault: Fault,
    pub(crate) handler: Handler,
    pub(crate) after: After,
}

fn indent(text: &str, width: usize) -> String {
    let pad = " ".repeat(width);
    text.lines().map(|line| format!("{pad}{line}\n")).collect()
}

const INNER: &str = "      - id: inner\n        set: {output: inner, value: '1'}\n";

fn fault(fault: Fault, divisor: &str) -> String {
    let body = match fault {
        Fault::Expression => format!("  set: {{output: work, value: '10 / {divisor}'}}\n"),
        Fault::Guard => {
            format!("  if: '10 / {divisor} > 1'\n  set: {{output: work, value: '3'}}\n")
        }
        Fault::When => format!(
            "  choose:\n    branches:\n      - when: '10 / {divisor} > 1'\n        steps:\n          - id: inner\n            set: {{output: inner, value: '1'}}\n"
        ),
        Fault::ForEachStart => {
            format!("  for_each:\n    variable: member\n    input: $input.bad\n    steps:\n{INNER}")
        }
        Fault::ReduceStart => format!(
            "  reduce:\n    variable: tally\n    input: $input.bad\n    initial: '0'\n    steps:\n{INNER}"
        ),
        Fault::CollectLimit => format!(
            "  collect:\n    variable: sheet\n    source: $vars.xs\n    pages: 1\n    items: 1\n    steps:\n{INNER}"
        ),
        Fault::LoopLeaf => String::from(
            "  for_each:\n    variable: member\n    input: $vars.xs\n    steps:\n      - id: inner\n        set: {output: inner, value: '10 / (1 - $member)'}\n",
        ),
        Fault::BranchLeaf => format!(
            "  together:\n    branches:\n      - label: a\n        steps:\n          - id: inner\n            set: {{output: inner, value: '1'}}\n      - label: b\n        steps:\n          - id: other\n            set: {{output: other, value: '10 / {divisor}'}}\n"
        ),
        Fault::Ask => String::from("  ask: {prompt: '$input.bad'}\n"),
        Fault::Wait => String::from("  wait: {event: '$vars.one', timeout: '$input.bad'}\n"),
    };
    format!("- id: work\n  on_error: {{handler: rescue}}\n{body}")
}

fn handler(handler: Handler, divisor: &str) -> String {
    match handler {
        Handler::Plain => String::from("- id: rescue\n  set: {output: rescue, value: '7'}\n"),
        Handler::Chained => format!(
            "- id: rescue\n  on_error: {{handler: second}}\n  set: {{output: rescue, value: '20 / {divisor}'}}\n- id: second\n  set: {{output: second, value: '9'}}\n"
        ),
    }
}

fn after(after: After) -> &'static str {
    match after {
        After::Nothing => "",
        After::Ask => "- id: hold\n  ask: {prompt: '$vars.prompt'}\n",
        After::TimedWait => "- id: hold\n  wait: {event: '$vars.one', timeout: '$vars.five'}\n",
        After::Action => "- id: hold\n  do: {action: '0', input: '$vars.one'}\n",
        After::DelayedRetry => {
            "- id: hold\n  try_again: {max_attempts: 2, delay: '5ms'}\n  do: {action: '0', input: '$vars.one'}\n"
        }
    }
}

fn last(body: &str) -> String {
    format!("{body}- id: tail\n  set: {{output: tail, value: '1'}}\n")
}

fn enclose(composite: Composite, body: &str) -> String {
    let body = last(body);
    match composite {
        Composite::Root => body,
        Composite::Choose => format!(
            "- id: group\n  choose:\n    branches:\n      - when: 'true'\n        steps:\n{}",
            indent(&body, 10)
        ),
        Composite::ForEach => format!(
            "- id: group\n  for_each:\n    variable: entry\n    input: $vars.xs\n    steps:\n{}",
            indent(&body, 6)
        ),
        Composite::Parallel => format!(
            "- id: group\n  for_each:\n    variable: entry\n    input: $vars.xs\n    at_once: 2\n    steps:\n{}",
            indent(&body, 6)
        ),
        Composite::Reduce => format!(
            "- id: group\n  reduce:\n    variable: total\n    input: $vars.xs\n    initial: '0'\n    steps:\n{}",
            indent(&body, 6)
        ),
        Composite::Collect => format!(
            "- id: group\n  collect:\n    variable: batch\n    source: $vars.xs\n    pages: 3\n    items: 1\n    steps:\n{}",
            indent(&body, 6)
        ),
        Composite::Repeat => format!(
            "- id: group\n  repeat:\n    max_attempts: 2\n    steps:\n{}",
            indent(&body, 6)
        ),
        Composite::Together => format!(
            "- id: group\n  together:\n    branches:\n      - label: a\n        steps:\n{}      - label: b\n        steps:\n          - id: other\n            set: {{output: other, value: '2'}}\n",
            indent(&body, 10)
        ),
    }
}

impl Case {
    pub(crate) fn name(&self) -> String {
        format!(
            "{:?} x {:?} x {:?} then {:?}",
            self.composite, self.fault, self.handler, self.after
        )
    }

    /// Item 1 fails, item 2 does not, item 3 fails again.
    fn divisor(&self) -> &'static str {
        match self.composite {
            Composite::ForEach | Composite::Parallel => "$entry",
            Composite::Reduce => "$total",
            _ => "$vars.zero",
        }
    }

    pub(crate) fn source(&self) -> String {
        let body = format!(
            "{}{}{}",
            fault(self.fault, self.divisor()),
            handler(self.handler, self.divisor()),
            after(self.after)
        );
        let inputs = match self.fault {
            Fault::ForEachStart | Fault::ReduceStart | Fault::Ask | Fault::Wait => {
                "inputs: {bad: any}\n"
            }
            _ => "",
        };
        format!(
            "version: velvet-ballistics/v1\nname: handled\nwhen: {{manual: {{}}}}\n{inputs}vars: {{prompt: 'Review', zero: 0, one: 1, five: 5, xs: [0, 1, 0]}}\nsteps:\n{}  - id: done\n    finish: {{result: '$vars.one'}}\n",
            indent(&enclose(self.composite, &body), 2)
        )
    }
}
