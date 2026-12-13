// `crates/vb_compile/src/mod_compile_lowering/part_04.rs:97-178` and to
// `crates/vb_compile/src/mod_compile_lowering/part_05_digest.rs:96-112`.
//      `UnsupportedStepPrimitive` error arm at part_04.rs:172-177.
//   1. `use super::*;` at the top of part_04.rs:2 — when the file is
//      part_04.rs:13-18 — `vb_core` is not registered as an extern
//   4. `super::super::SlotCompiler` at part_05_ir.rs:9 — the
//                                              (part_05_digest.rs:96-112)
//                                              (part_05_ir.rs:43-50) `[verifier::external]`
//                                              (body_constants.rs:3-28) `[verifier::external]`
//                                              (part_12.rs:152-157) `[verifier::external]`
//                                              (part_04.rs:97-180) `[verifier::external]`
// DRIFT POLICY: `crates/vb_compile/src/mod_compile_lowering/part_04.rs:97-178`
//   - `canonical_primitive_name`     <- part_05_digest.rs:96-112 (verbatim body)
//   - `lower_set`                    <- part_05_ir.rs:43-50
//   - `body_constant_index`          <- body_constants.rs:3-28
//   - `integer_error_value`          <- part_12.rs:152-157
//   - `emit_single_body_set`         <- part_04.rs:97-180
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]
#![allow(unused_imports)]

use vstd::prelude::*;



#[derive(Clone, Copy)]
pub struct StepIdx(pub u16);

impl StepIdx {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u16 {
        self.0
    }

    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Copy)]
pub struct SlotIdx(pub u16);

impl SlotIdx {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u16 {
        self.0
    }

    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

// Mirror of `ActionId` (u16 newtype) at `crates/vb_core/src/ids/mod.rs:52`.
// part_04.rs:164.
#[derive(Clone, Copy)]
pub struct ActionId(pub u16);

impl ActionId {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u16 {
        self.0
    }
}

// Mirror of `ConstIdx` (u16 newtype) at `crates/vb_core/src/ids/mod.rs:54`.
#[derive(Clone, Copy)]
pub struct ConstIdx(pub u16);

impl ConstIdx {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u16 {
        self.0
    }
}

// Production `StepAst` (yaml_ast/types/step.rs:30) and `StepPrimitive`
// (yaml_ast/types/step.rs:43) are the AST types passed to

// `crates/vb_yaml/src/yaml_ast/types/step.rs:43`. All twelve production
// `Do` at part_04.rs:120 and 127; every other variant falls through to
// arm at part_04.rs:172-177, so the discriminant set must mirror
pub enum StepPrimitive {
    Set {
        output: &'static str,
        value: &'static str,
    },
    Save {
        value: ScalarValue,
    },
    Do {
        action: &'static str,
        input: &'static str,
    },
    Choose {
        branches: Vec<ChooseBranch>,
        otherwise: Option<&'static str>,
    },
    ForEach {
        variable: &'static str,
        input: &'static str,
        at_once: Option<u32>,
        body: Vec<StepAst>,
    },
    Together {
        branches: Vec<TogetherBranch>,
    },
    Collect {
        variable: &'static str,
        source: &'static str,
        pages: Option<u32>,
        items: Option<u32>,
        body: Vec<StepAst>,
    },
    Aggregate {
        variable: &'static str,
        input: &'static str,
        initial: &'static str,
        body: Vec<StepAst>,
    },
    Repeat {
        max_attempts: u16,
        body: Vec<StepAst>,
    },
    Wait {
        event: Option<&'static str>,
        timeout: Option<&'static str>,
    },
    Ask {
        prompt: &'static str,
        timeout: Option<&'static str>,
    },
    Finish {
        result: ScalarValue,
    },
    // maps it to `"unknown"` at part_05_digest.rs:106.
    Other,
}

// `crates/vb_yaml/src/yaml_ast/types/step.rs:100`. Integer discriminant
pub enum ScalarValue {
    String(&'static str),
    Integer(i64),
}

// `crates/vb_yaml/src/yaml_ast/types/step.rs:106`.
pub struct ChooseBranch {
    pub when: &'static str,
    pub steps: Vec<StepAst>,
}

// `crates/vb_yaml/src/yaml_ast/types/step.rs:112`.
pub struct TogetherBranch {
    pub label: &'static str,
    pub steps: Vec<StepAst>,
}

// `crates/vb_yaml/src/yaml_ast/types/step.rs:30`. Field names match
pub struct StepAst {
    pub id: &'static str,
    pub name: Option<&'static str>,
    pub condition: Option<&'static str>,
    pub primitive: StepPrimitive,
    pub with: Option<&'static str>,
    pub retry: Option<RetryPolicy>,
    pub on_error: Option<ErrorHandlerAst>,
    pub then: Option<&'static str>,
}

// `crates/vb_yaml/src/yaml_ast/types/step.rs:118`.
pub struct RetryPolicy {
    pub max_attempts: u16,
    pub delay: Option<&'static str>,
}

// `crates/vb_yaml/src/yaml_ast/types/step.rs:124`.
pub struct ErrorHandlerAst {
    pub handler: &'static str,
}

// `crates/vb_compile/src/mod_compile_errors/kind.rs:11` is `#[non_exhaustive]`
// subset (verified by reading part_04.rs:97-180 line by line):
//   - StepFieldShape { step, field, expected }  (part_04.rs:106, 113, 130, 146)
//   - UnsupportedStepPrimitive { step, primitive }  (part_04.rs:173)
//   - PrimitiveLoweringLimitExceeded { primitive, field, value, limit }  (part_04.rs:137)
//   - SlotIndexOutOfRange { value }  (part_04.rs:153)

//   - `StepFieldShape`                   <- crates/vb_compile/src/mod_compile_errors/kind.rs:123
//   - `UnsupportedStepPrimitive`         <- crates/vb_compile/src/mod_compile_errors/kind.rs:117
//   - `PrimitiveLoweringLimitExceeded`   <- crates/vb_compile/src/mod_compile_errors/kind.rs:140 (Do action branch)
//   - `SlotIndexOutOfRange`              <- crates/vb_compile/src/mod_compile_errors/kind.rs:127 (Do input branch)
pub enum CompileError {
    StepFieldShape {
        step: usize,
        field: &'static str,
        expected: &'static str,
    },
    UnsupportedStepPrimitive {
        step: usize,
        primitive: &'static str,
    },
    PrimitiveLoweringLimitExceeded {
        primitive: &'static str,
        field: &'static str,
        value: usize,
        limit: usize,
    },
    SlotIndexOutOfRange {
        value: i64,
    },
    Other,
}

// `CompileErrors` at `crates/vb_compile/src/mod_compile_errors/collection.rs:9`.
pub struct CompileErrors(pub Vec<CompileError>);

// `SetConst` (via `lower_set` at part_04.rs:124) and `Do` (at
// part_04.rs:161-169). The unmodeled variants do not affect the

// `crates/vb_core/src/workflow/retry_policy.rs:5-8`. Serde derives are omitted.
#[derive(Clone, Copy)]
pub struct CompiledRetryPolicy {
    pub max_attempts: u16,
    pub delay_ms: u64,
}

// `crates/vb_core/src/workflow/node.rs:8-14`. Every field name,
pub struct CompiledNode {
    pub id: StepIdx,
    pub output: NodeOutput,
    pub routing: NodeRouting,
    pub kind: CompiledNodeKind,
    pub retry: Option<CompiledRetryPolicy>,
}

// `crates/vb_core/src/workflow/node.rs:17-20`.
#[derive(Clone, Copy)]
pub enum NodeOutput {
    Discard,
    Slot(SlotIdx),
}

impl NodeOutput {
    pub const fn slot(self) -> Option<SlotIdx> {
        match self {
            Self::Discard => None,
            Self::Slot(slot) => Some(slot),
        }
    }
}

// `crates/vb_core/src/workflow/node.rs:33-36`.
#[derive(Clone, Copy)]
pub struct NodeRouting {
    pub next: NodeContinuation,
    pub error: ErrorRouting,
}

// `crates/vb_core/src/workflow/node.rs:39-42`.
#[derive(Clone, Copy)]
pub enum NodeContinuation {
    End,
    Step(StepIdx),
}

impl NodeContinuation {
    pub const fn step(self) -> Option<StepIdx> {
        match self {
            Self::End => None,
            Self::Step(step) => Some(step),
        }
    }
}

// `crates/vb_core/src/workflow/node.rs:73-79`.
#[derive(Clone, Copy)]
pub enum ErrorRouting {
    None,
    Handler {
        handler: StepIdx,
        error_slot: Option<SlotIdx>,
    },
}

impl ErrorRouting {
    pub const fn handler(self) -> Option<StepIdx> {
        match self {
            Self::None => None,
            Self::Handler { handler, .. } => Some(handler),
        }
    }
}

// `crates/vb_core/src/workflow/node_kind.rs:12-153`. Restricted to the
pub enum CompiledNodeKind {
    SetConst {
        value: ConstIdx,
    },
    Do {
        action: ActionId,
        input: SlotIdx,
    },
    Other,
}

// `crates/vb_compile/src/mod_compile_lowering/part_07.rs:135` with
// (which it is in the Set/Do success arms at part_04.rs:124 and 161).

// `crates/vb_compile/src/mod_compile_lowering/part_07.rs:135`.
#[derive(Default)]
pub struct SlotCompiler {
    slots: Vec<SlotIdx>,
    nodes: Vec<CompiledNode>,
}

impl SlotCompiler {
    #[verifier::external]
    pub fn new() -> Self {
        Self::default()
    }

    // Mirror of `SlotCompiler::record_slot` at part_08.rs:111. Records that the given slot was produced.
    #[verifier::external]
    pub fn record_slot(&mut self, slot: SlotIdx) {
        self.slots.push(slot);
    }

    // Mirror of `SlotCompiler::push_node` at part_08.rs:134. Appends a
    #[verifier::external]
    pub fn push_node(&mut self, node: CompiledNode) {
        self.nodes.push(node);
    }

    #[verifier::external]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    #[verifier::external]
    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }
}

// `crates/vb_compile/src/mod_compile_lowering/part_05_digest.rs:96-112`.
// `UnsupportedStepPrimitive` error arm at part_04.rs:172-177.

// `crates/vb_compile/src/mod_compile_lowering/part_05_digest.rs:96-112`.
// verbatim (part_05_digest.rs:96-112); the spec-side
#[verifier::external]
pub fn canonical_primitive_name(primitive: &StepPrimitive) -> &'static str {
    match primitive {
        StepPrimitive::Set { .. } => "set",
        StepPrimitive::Save { .. } => "save",
        StepPrimitive::Do { .. } => "do",
        StepPrimitive::Choose { .. } => "choose",
        StepPrimitive::ForEach { .. } => "for_each",
        StepPrimitive::Together { .. } => "together",
        StepPrimitive::Collect { .. } => "collect",
        StepPrimitive::Aggregate { .. } => "reduce",
        StepPrimitive::Repeat { .. } => "repeat",
        StepPrimitive::Wait { .. } => "wait",
        StepPrimitive::Ask { .. } => "ask",
        StepPrimitive::Finish { .. } => "finish",
        _ => "unknown",
    }
}


// Mirrors the discriminant test at part_04.rs:120
#[verifier::external]
pub fn is_set_primitive(primitive: &StepPrimitive) -> bool {
    matches!(primitive, StepPrimitive::Set { .. })
}

// Mirrors the discriminant test at part_04.rs:127
#[verifier::external]
pub fn is_do_primitive(primitive: &StepPrimitive) -> bool {
    matches!(primitive, StepPrimitive::Do { .. })
}


// `crates/vb_compile/src/mod_compile_lowering/part_05_ir.rs:43-50`.
#[verifier::external]
pub fn lower_set(
    _id: StepIdx,
    _output: SlotIdx,
    _value: ConstIdx,
    _next: Option<StepIdx>,
) -> CompiledNode {
    loop {}
}

// `crates/vb_compile/src/mod_compile_lowering/body_constants.rs:3-28`.
#[verifier::external]
pub fn body_constant_index(
    _builder: &mut SlotCompiler,
    _value: &str,
    _step: usize,
    _reuse_first_constant: bool,
) -> Result<ConstIdx, CompileErrors> {
    loop {}
}

// `crates/vb_compile/src/mod_compile_lowering/part_12.rs:152-157`.
#[verifier::external]
pub fn integer_error_value(_value: i64) -> usize {
    loop {}
}

// `crates/vb_compile/src/mod_compile_lowering/part_04.rs:97-178`.
#[verifier::external]
#[allow(clippy::too_many_arguments)]
pub fn emit_single_body_set(
    _body: &[StepAst],
    _id: StepIdx,
    _diagnostic_step: usize,
    _slot: SlotIdx,
    _next: Option<StepIdx>,
    _builder: &mut SlotCompiler,
    _reuse_first_constant: bool,
) -> Result<(), CompileErrors> {
    loop {}
}


#[verifier::external]
pub fn make_set_primitive(output: &'static str, value: &'static str) -> StepPrimitive {
    StepPrimitive::Set { output, value }
}

#[verifier::external]
pub fn make_do_primitive(action: &'static str, input: &'static str) -> StepPrimitive {
    StepPrimitive::Do { action, input }
}

#[verifier::external]
pub fn make_primitive_by_name(name: &'static str) -> StepPrimitive {
    let _ = name;
    StepPrimitive::Other
}

#[verifier::external]
pub fn make_step_ast(id: &'static str, primitive: StepPrimitive) -> StepAst {
    StepAst {
        id,
        name: None,
        condition: None,
        primitive,
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }
}
