#![forbid(unsafe_code)]
//! Lower a checked Flow workflow into the IR that YAML workflows use.
//!
//! [`compile_flow`] is the only way in. It runs the Velvet checker against the host
//! contract first, so no plan exists for a program that its host did not approve.
mod builder;
mod error;
mod expr;
mod graph;
#[cfg(test)]
mod tests;
mod types;
mod value;

pub use error::FlowError;
pub use value::FlowValue;

use builder::Tables;
use core::num::NonZeroU64;
use error::Check;
use vb_core::WorkflowParts;
use vb_core::ids::{SlotIdx, StepIdx, WorkflowDigest};
use vb_core::root_bundle::OwnedRootBundle;
use vb_core::value_store::ValueStore;
use vb_core::workflow::CompiledInputSlot;
use vb_core::workflow::source_metadata::{WorkflowSourceMetadata, seed_source_symbols};
use vb_core::{BoundednessPolicy, CompiledWorkflow, ResourceContract, SlotValue, Taint};
use velvet_compiler::flow::Accepted;
use velvet_compiler::{Json, Ty};

/// The slot that holds the input of every Flow plan.
const INPUT: SlotIdx = SlotIdx::new(0);
/// Names the lowering rules. Change it when the same source gets a different plan.
const LOWERING: &[u8] = b"velvet/flow-ir/1";

/// A plan that came from a checked Flow file, with the types of its boundary.
#[derive(Debug)]
pub struct FlowPlan {
    workflow: CompiledWorkflow,
    input: Ty,
    output: Ty,
    deadline: NonZeroU64,
    builds: u64,
}

/// Check `source` against `contract` and lower it.
///
/// # Errors
/// A refused check, a construct that the runtime does not support yet, or a plan
/// that passes a runtime limit.
pub fn compile_flow(source: &str, contract: &str) -> Check<FlowPlan> {
    let flow = velvet_compiler::flow::accept(source, contract).map_err(FlowError::Refused)?;
    types::carried(flow.input(), "the input type", true)?;
    types::carried(flow.output(), "the result type", false)?;
    let tables = graph::lower(&flow)?;
    let builds = tables.builds;
    let parts = plan_parts(
        flow.name(),
        flow.input(),
        tables,
        identity(source, contract),
    )?;
    Ok(FlowPlan {
        workflow: checked(parts)?,
        input: flow.input().clone(),
        output: flow.output().clone(),
        deadline: deadline(&flow)?,
        builds,
    })
}

/// The program, its host contract, the checker and the lowering rules. The digest of
/// the plan covers this, so no stored run can move to another contract.
fn identity(source: &str, contract: &str) -> WorkflowDigest {
    let mut hasher = blake3::Hasher::new();
    for part in [
        LOWERING,
        velvet_compiler::VERSION.as_bytes(),
        source.as_bytes(),
        contract.as_bytes(),
    ] {
        hasher.update(blake3::hash(part).as_bytes());
    }
    WorkflowDigest::from_bytes(hasher.finalize().into())
}

/// The runtime ends a run at its deadline. It must never end one sooner than declared.
fn deadline(flow: &Accepted) -> Check<NonZeroU64> {
    let most = BoundednessPolicy::DEFAULT.absolute_max_run_time_seconds;
    u64::try_from(flow.seconds())
        .ok()
        .filter(|seconds| *seconds <= most)
        .and_then(NonZeroU64::new)
        .ok_or(FlowError::Limit("seconds in `to`"))
}

/// The store of a run must hold the texts, the input and every value built.
fn contract(tables: &Tables, input: &Ty) -> Check<ResourceContract> {
    let texts = u64::try_from(tables.symbols.len()).map_err(|_| FlowError::Limit("texts"))?;
    let values = types::stored_values(input)
        .saturating_add(tables.builds)
        .saturating_add(texts);
    let mut contract = ResourceContract::DEFAULT;
    let values = u16::try_from(values).unwrap_or(u16::MAX);
    contract.max_slots = contract.max_slots.max(values).max(tables.slots);
    let steps = u16::try_from(tables.nodes.len()).map_err(|_| FlowError::Limit("steps"))?;
    contract.max_steps = contract.max_steps.max(steps);
    Ok(contract)
}

fn plan_parts(
    name: &str,
    input: &Ty,
    tables: Tables,
    identity: WorkflowDigest,
) -> Check<WorkflowParts> {
    let resource_contract = contract(&tables, input)?;
    let (kind, constraint) = types::constraint(input).ok_or(FlowError::Limit("input type"))?;
    let metadata = WorkflowSourceMetadata::try_new(tables.symbols, Box::default())
        .map_err(|error| FlowError::Plan(error.to_string()))?;
    Ok(WorkflowParts {
        name: name.into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        semantic_source_identity: Some(identity),
        symbols_count: metadata.symbols_count(),
        source_metadata: Some(Box::new(metadata)),
        nodes: tables.nodes,
        expressions: tables.expressions,
        accessors: tables.accessors,
        constants: tables.constants,
        slot_count: tables.slots,
        entry: StepIdx::new(0),
        resource_contract,
        step_names: tables.names,
        input_slots: Box::from([CompiledInputSlot {
            slot: INPUT,
            kind,
            constraint,
        }]),
    })
}

/// The same digest rule and the same gates as a YAML plan.
fn checked(mut parts: WorkflowParts) -> Check<CompiledWorkflow> {
    let encoded =
        postcard::to_allocvec(&parts).map_err(|error| FlowError::Plan(error.to_string()))?;
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&encoded).into());
    vb_validate::shared::validate(&parts).map_err(|error| FlowError::Plan(error.to_string()))?;
    crate::mod_compile_lowering::checked_workflow(parts)
        .map_err(|error| FlowError::Plan(error.to_string()))
}

impl FlowPlan {
    #[must_use]
    pub const fn workflow(&self) -> &CompiledWorkflow {
        &self.workflow
    }

    /// The root deadline in seconds, counted from the accepted start.
    #[must_use]
    pub const fn deadline(&self) -> NonZeroU64 {
        self.deadline
    }

    /// Check a JSON input against the host's input type and store it for a run.
    ///
    /// # Errors
    /// Names the first value that does not fit, or the runtime limit that it passes.
    pub fn input(&self, json: &str) -> Check<OwnedRootBundle> {
        let json = Json::parse(json).map_err(|code| FlowError::Input {
            path: "in".into(),
            expected: format!("one closed JSON value without floats ({code})"),
        })?;
        let refused = |error: String| FlowError::Input {
            path: "in".into(),
            expected: error,
        };
        let limit = self.workflow.resource_contract().max_slots;
        let mut store = ValueStore::with_max_slots(limit);
        let metadata = self.workflow.source_metadata();
        let texts = metadata.map_or(&[][..], WorkflowSourceMetadata::symbols);
        if let Some(metadata) = metadata {
            seed_source_symbols(metadata, &mut store).map_err(|e| refused(e.to_string()))?;
        }
        let mut input = value::InputStore::new(store, texts)?;
        let root = input.insert(&self.input, &json)?;
        let used = input.store.total_arena_count().saturating_add(self.builds);
        if used > u64::from(limit) {
            return Err(FlowError::Limit("values in one run"));
        }
        let roots = Box::from([(INPUT, root, Taint::Clean)]);
        OwnedRootBundle::new(roots, input.store.checkpoint_v1(), &self.workflow)
            .map_err(|error| refused(error.to_string()))
    }

    /// Read the result of a finished run and check it against the declared type.
    ///
    /// # Errors
    /// The value does not belong to the result type of the contract.
    pub fn result(&self, value: SlotValue, store: &ValueStore) -> Check<FlowValue> {
        value::read(&self.output, value, store)
    }
}
