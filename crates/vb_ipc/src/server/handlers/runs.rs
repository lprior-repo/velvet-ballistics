#![forbid(unsafe_code)]

use vb_core::ids::SlotIdx;
use vb_core::value::SlotValue;
use vb_core::workflow::CompiledWorkflow;
use vb_runtime::runtime::Runtime;

use super::submit_policy::{self, Kind};
use super::{MAX_SUBMIT_INPUT_LEN, decode_payload, ipc_error_response, sanitize_runtime_error};
use crate::server::{IpcResponse, IpcServerError, WorkflowResolutionError, WorkflowResolver};
use vb_runtime::RuntimeError;

use crate::{IpcCommand, SubmitRunPayload};

pub fn handle_submit_run(
    header: &crate::IpcFrameHeader,
    payload: &[u8],
    runtime: &mut Runtime,
    resolver: Option<&mut dyn WorkflowResolver>,
) -> IpcResponse {
    decode_submit(header.command, payload).map_or_else(
        |response| response,
        |submit| submit_resolved_workflow(header.command, submit, runtime, resolver),
    )
}

pub(crate) fn handle_socket_submit(
    command: IpcCommand,
    payload: &[u8],
    runtime: &mut Runtime,
    resolver: Option<&mut dyn WorkflowResolver>,
) -> Result<IpcResponse, IpcServerError> {
    let submit = match decode_submit(command, payload) {
        Ok(submit) => submit,
        Err(response) => return Ok(response),
    };
    let run = submit.run_id;
    let response = admit_submission(submit, runtime, resolver)?;
    if matches!(response, IpcResponse::AcceptedRun { .. }) {
        runtime
            .persist_admitted_run(run)
            .map_err(|source| IpcServerError::SubmissionFailed { source })?;
    }
    Ok(response)
}

fn submit_kind(command: IpcCommand) -> Kind {
    match command {
        IpcCommand::SubmitRun => Kind::Named,
        IpcCommand::SubmitRunInline => Kind::Inline,
        _ => Kind::Other,
    }
}

fn decode_submit(command: IpcCommand, payload: &[u8]) -> Result<SubmitRunPayload, IpcResponse> {
    let (kind, submit) = match decode_payload::<crate::IpcPayload>(payload)? {
        crate::IpcPayload::SubmitRun(submit) => (Kind::Named, submit),
        crate::IpcPayload::SubmitRunInline(submit) => (Kind::Inline, submit),
        _ => return Err(IpcResponse::CommandPayloadMismatch),
    };
    if submit_policy::accepts(submit_kind(command), Some(kind)) {
        Ok(submit)
    } else {
        Err(IpcResponse::CommandPayloadMismatch)
    }
}

pub fn handle_submit_run_inline(
    payload: &[u8],
    runtime: &mut Runtime,
    resolver: Option<&mut dyn WorkflowResolver>,
) -> IpcResponse {
    let header = crate::IpcFrameHeader::new(IpcCommand::SubmitRunInline, 0, 0, 0);
    handle_submit_run(&header, payload, runtime, resolver)
}

pub fn submit_resolved_workflow(
    command: IpcCommand,
    submit: SubmitRunPayload,
    runtime: &mut Runtime,
    resolver: Option<&mut dyn WorkflowResolver>,
) -> IpcResponse {
    if !submit_policy::accepts(submit_kind(command), None) {
        return IpcResponse::CommandPayloadMismatch;
    }
    admit_submission(submit, runtime, resolver).unwrap_or_else(|error| IpcResponse::RuntimeError {
        message: sanitize_runtime_error(&error),
    })
}

fn admit_submission(
    submit: SubmitRunPayload,
    runtime: &mut Runtime,
    resolver: Option<&mut dyn WorkflowResolver>,
) -> Result<IpcResponse, IpcServerError> {
    if submit.run_id.get() == 0 {
        return Ok(IpcResponse::BadRequest);
    }
    if let Some(response) = submit_input_error(&submit) {
        return Ok(response);
    }
    let Some(resolver) = resolver else {
        return Ok(IpcResponse::WorkflowResolutionRequired);
    };
    let resolved = match resolve_submission(&submit, resolver) {
        Ok(resolved) => resolved,
        Err(response) => return Ok(response),
    };
    resolver.prepare_runtime(runtime, &resolved.workflow);
    let run = submit.run_id;
    match runtime.admit_compiled_submission(
        run,
        resolved.workflow,
        &resolved.inputs,
        resolved.grants,
        &resolved.contracts,
    ) {
        Ok(()) => Ok(IpcResponse::AcceptedRun { run_id: run.get() }),
        Err(error) => submission_error(error),
    }
}

fn submit_input_error(submit: &SubmitRunPayload) -> Option<IpcResponse> {
    if crate::frame_size::admitted(submit.input.len(), MAX_SUBMIT_INPUT_LEN) {
        return None;
    }
    Some(IpcResponse::PayloadError {
        diagnostic: crate::IpcError::PayloadDecodeFailed
            .diagnostic_code()
            .code(),
        message: String::from("submit input exceeds maximum allowed size"),
    })
}

struct ResolvedSubmission {
    workflow: CompiledWorkflow,
    inputs: Box<[(SlotIdx, SlotValue)]>,
    contracts: Box<[vb_core::action::ActionContract]>,
    grants: vb_core::CapabilitySet,
}

fn resolve_submission(
    submit: &SubmitRunPayload,
    resolver: &mut dyn WorkflowResolver,
) -> Result<ResolvedSubmission, IpcResponse> {
    let workflow = resolver
        .resolve_workflow(submit.workflow)
        .map_err(|error| match error {
            WorkflowResolutionError::Required => IpcResponse::WorkflowResolutionRequired,
            WorkflowResolutionError::NotFound | WorkflowResolutionError::InvalidArtifact => {
                IpcResponse::WorkflowResolutionUnsupported
            }
        })?;
    if !super::submission_identity::matches_digest(
        &workflow.digest().as_bytes(),
        &submit.workflow.as_bytes(),
    ) {
        return Err(IpcResponse::WorkflowDigestMismatch);
    }
    let inputs = map_submit_inputs(&workflow, &submit.input)?;
    let contracts = resolver.resolve_action_contracts(&workflow);
    let grants = resolver.resolve_capability_grants(&workflow);
    Ok(ResolvedSubmission {
        workflow,
        inputs,
        contracts,
        grants,
    })
}

fn submission_error(error: RuntimeError) -> Result<IpcResponse, IpcServerError> {
    match error {
        RuntimeError::RunAlreadyExists
        | RuntimeError::QueueFull
        | RuntimeError::JournalFull { .. }
        | RuntimeError::ActiveRunCapacityExceeded { .. }
        | RuntimeError::ResourceQuotaExceeded { .. } => Ok(IpcResponse::RuntimeError {
            message: format!(
                "0x{:04X}: {}",
                error.diagnostic_code().code(),
                sanitize_runtime_error(&error)
            ),
        }),
        RuntimeError::StorageJournalAppend { .. }
        | RuntimeError::AdmissionHeaderPersistenceFailed { .. }
        | RuntimeError::JournalPoisoned
        | RuntimeError::RollbackFailed { .. }
        | RuntimeError::ResourceAccountingUnderflow { .. }
        | RuntimeError::UnsupportedAsyncStrictAck
        | RuntimeError::EncodeFailed => Err(IpcServerError::SubmissionFailed { source: error }),
        _ => Ok(IpcResponse::RuntimeError {
            message: sanitize_runtime_error(&error),
        }),
    }
}

fn decode_submit_values(bytes: &[u8], slots: usize) -> Result<Box<[SlotValue]>, IpcResponse> {
    let invalid = || ipc_error_response(crate::IpcError::PayloadDecodeFailed);
    let values: Box<[SlotValue]> = if bytes.is_empty() {
        Box::from([])
    } else {
        let (count, _) = postcard::take_from_bytes::<usize>(bytes).map_err(|_| invalid())?;
        if count > slots {
            return Err(invalid());
        }
        let (values, remainder) =
            postcard::take_from_bytes::<Box<[SlotValue]>>(bytes).map_err(|_| invalid())?;
        if !remainder.is_empty() {
            return Err(invalid());
        }
        values
    };
    if values.len() > slots {
        return Err(invalid());
    }
    Ok(values)
}

#[cfg(feature = "test-util")]
pub fn fuzz_submit_count(bytes: &[u8], slots: usize) -> Result<usize, IpcResponse> {
    decode_submit_values(bytes, slots).map(|values| values.len())
}

fn map_submit_inputs(
    workflow: &CompiledWorkflow,
    bytes: &[u8],
) -> Result<Box<[(SlotIdx, SlotValue)]>, IpcResponse> {
    let invalid = || ipc_error_response(crate::IpcError::PayloadDecodeFailed);
    let declarations = workflow.input_slots();
    let values = decode_submit_values(bytes, declarations.len())?;

    let mut mapped = Vec::new();
    mapped
        .try_reserve_exact(declarations.len())
        .map_err(|_| invalid())?;
    for (position, declaration) in declarations.iter().enumerate() {
        if values.get(position).is_none()
            && workflow.source_metadata().is_some_and(|metadata| {
                metadata
                    .secret_requirements()
                    .iter()
                    .any(|binding| binding.slot() == Some(declaration.slot))
            })
        {
            continue;
        }
        let value = if let Some(value) = values.get(position) {
            Some(*value)
        } else if declaration.constraint.requires_value()
            || declaration.constraint.default_cold.is_some()
        {
            return Err(invalid());
        } else {
            declaration.constraint.default_value
        };
        let Some(value) = value else {
            continue;
        };
        vb_core::input_validation::validate_scalar_input_value(declaration, value, workflow)
            .map_err(|_| invalid())?;
        mapped.push((declaration.slot, value));
    }
    Ok(mapped.into_boxed_slice())
}

#[cfg(test)]
mod input_properties {
    use super::*;
    use crate::server::trace::tests::chain_workflow;
    use proptest::prelude::*;

    struct Resolution(Result<CompiledWorkflow, WorkflowResolutionError>);

    impl WorkflowResolver for Resolution {
        fn resolve_workflow(
            &mut self,
            _: vb_core::WorkflowDigest,
        ) -> Result<CompiledWorkflow, WorkflowResolutionError> {
            self.0.clone()
        }
    }

    #[test]
    fn resolution_precedes_input_decoding() -> proptest::test_runner::TestCaseResult {
        use WorkflowResolutionError::{InvalidArtifact, NotFound, Required};
        let workflow = chain_workflow()?;
        let mut digest = workflow.digest().as_bytes();
        digest[31] ^= 1;
        let mut submit = SubmitRunPayload {
            run_id: vb_core::RunId::new(42),
            workflow: vb_core::WorkflowDigest::from_bytes(digest),
            input: vec![0xff],
        };
        for (result, response) in [
            (Err(Required), IpcResponse::WorkflowResolutionRequired),
            (Err(NotFound), IpcResponse::WorkflowResolutionUnsupported),
            (
                Err(InvalidArtifact),
                IpcResponse::WorkflowResolutionUnsupported,
            ),
            (Ok(workflow.clone()), IpcResponse::WorkflowDigestMismatch),
        ] {
            let error = resolve_submission(&submit, &mut Resolution(result)).err();
            prop_assert_eq!(error, Some(response));
        }
        submit.workflow = workflow.digest();
        let error = resolve_submission(&submit, &mut Resolution(Ok(workflow))).err();
        let malformed = matches!(error, Some(IpcResponse::PayloadError { .. }));
        prop_assert!(malformed);
        Ok(())
    }

    proptest! {
        #[test]
        fn positional_values_bind_declared_slots(number in any::<i64>(), flag in any::<bool>()) {
            use vb_core::workflow::{CompiledInputConstraint, CompiledInputSlot, InputSlotKind};

            let mut parts = chain_workflow()?.to_parts();
            parts.slot_count = 4;
            parts.input_slots = Box::new([
                CompiledInputSlot {
                    slot: SlotIdx::new(1),
                    kind: InputSlotKind::I64,
                    constraint: CompiledInputConstraint::required(),
                },
                CompiledInputSlot {
                    slot: SlotIdx::new(3),
                    kind: InputSlotKind::Bool,
                    constraint: CompiledInputConstraint {
                        default_value: Some(SlotValue::Bool(!flag)),
                        ..CompiledInputConstraint::unconstrained()
                    },
                },
            ]);
            let workflow = CompiledWorkflow::try_from_parts(parts)?;
            let first = SlotValue::I64(number);
            let second = SlotValue::Bool(flag);
            for (values, expected) in [(&[first][..], !flag), (&[first, second][..], flag)] {
                let wire = postcard::to_allocvec(values)?;
                let mapped = map_submit_inputs(&workflow, &wire);
                prop_assert_eq!(mapped.as_deref().ok(), Some(&[
                    (SlotIdx::new(1), first), (SlotIdx::new(3), SlotValue::Bool(expected)),
                ][..]));
            }
            for invalid in [&[][..], &[second], &[first, first], &[first, second, second]] {
                let wire = postcard::to_allocvec(invalid)?;
                let refused = matches!(map_submit_inputs(&workflow, &wire), Err(IpcResponse::PayloadError { .. }));
                prop_assert!(refused);
            }
        }

        #[test]
        fn zero_input_workflow_accepts_only_empty_vector(
            items in prop::collection::vec(any::<i64>(), 0..8),
            tail in prop::collection::vec(any::<u8>(), 0..5),
        ) {
            let workflow = chain_workflow()?;
            prop_assert!(workflow.input_slots().is_empty());
            let values: Vec<_> = items.into_iter().map(SlotValue::I64).collect();
            let mut bytes = postcard::to_allocvec(&values)?;
            bytes.extend_from_slice(&tail);
            let result = map_submit_inputs(&workflow, &bytes);
            if values.is_empty() && tail.is_empty() {
                prop_assert!(result.is_ok_and(|mapped| mapped.is_empty()));
                prop_assert!(map_submit_inputs(&workflow, &[]).is_ok_and(|mapped| mapped.is_empty()));
            } else {
                let refused = matches!(result, Err(IpcResponse::PayloadError { .. }));
                prop_assert!(refused);
            }
        }
    }
}
