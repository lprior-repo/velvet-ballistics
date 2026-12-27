use crate::journal::StorageRuntimeJournal;
use crate::runtime::live_policy_dispatch::AdmissionEvalContext;
use crate::runtime::registered_executor::RegisteredExecutionError;
use crate::runtime::tlc_paths::{Check, replay};
use vb_core::policy::{DecisionCode, PinnedAdmissionPolicy, PolicyDigest, PolicyLayer, PolicyRule};
use vb_storage::journal::EmergencyDenyState;
use vb_storage::{FjallJournal, JournalEvent};

const RUN: RunId = RunId::new(97_101);
const ACTION: ActionId = ActionId::new(0);
const DIGEST: PolicyDigest = PolicyDigest::from_bytes([9; 32]);

struct Server {
    dir: tempfile::TempDir,
    db: Arc<FjallJournal>,
    runtime: Runtime,
}

fn open(dir: &tempfile::TempDir) -> Check<(Arc<FjallJournal>, Runtime)> {
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let config = ShardConfig {
        policy: RuntimePolicy::Strict,
        ..runtime_config()
    };
    let journal = StorageRuntimeJournal::shared_strict(db.clone());
    Ok((db, Runtime::new(NonZeroUsize::MIN, config, journal)?))
}

/// A run that stands at its action, with the ticket issued.
fn waiting_for_action() -> Check<Server> {
    let mut parts = suspended_workflow().ok_or("workflow")?.to_parts();
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&parts)?).into());
    let workflow = vb_core::CompiledWorkflow::try_from_parts(parts)?;
    let contract = ActionContract {
        required_capabilities: Box::default(),
        ..action_contract(ACTION, 1, 1)
    };
    let dir = tempfile::tempdir()?;
    let (db, mut runtime) = open(&dir)?;
    vb_storage::submit_artifact_with_contracts(
        &db,
        &workflow,
        RuntimePolicy::Strict,
        std::slice::from_ref(&contract),
    )?;
    runtime.submit_direct_with_inputs_grants_and_contracts(
        RUN,
        workflow,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(1))]),
        CapabilitySet::empty(),
        Box::from([contract]),
    )?;
    assert_eq!(runtime.tick_all(), Ok(true));
    Ok(Server { dir, db, runtime })
}

fn restart(server: Server) -> Check<Server> {
    let Server { dir, db, runtime } = server;
    drop(runtime);
    drop(db);
    let (db, mut runtime) = open(&dir)?;
    runtime.recover_and_resume(RUN)?;
    assert_eq!(runtime.tick_all(), Ok(true));
    Ok(Server { dir, db, runtime })
}

fn ask(server: &mut Server, taint: Taint, admission_pin: PinnedAdmissionPolicy) -> Check<String> {
    let runtime = &mut server.runtime;
    let ticket = runtime
        .lookup_pending_action_ticket(RUN, 0)
        .ok_or("no ticket")?;
    let decision = match runtime.evaluate_admission_and_persist(AdmissionEvalContext {
        ticket,
        admission_pin,
        encoded_bytes: vec![1],
        input_taint: taint,
    }) {
        Ok(decision) => decision,
        Err(RegisteredExecutionError::PolicyDenied(decision)) => {
            assert_eq!(decision.outcome, DecisionCode::Denied);
            return Ok(match decision.layer {
                PolicyLayer::Emergency => "DeniedEmergency".to_owned(),
                PolicyLayer::Live => "DeniedLive".to_owned(),
                PolicyLayer::Admission => "DeniedAdmission".to_owned(),
                other => return Err(format!("denied by {other:?}").into()),
            });
        }
        Err(error) => return Err(format!("{error:?}").into()),
    };
    assert_eq!(decision.outcome, DecisionCode::Allowed);
    Ok("Allowed".to_owned())
}

fn allow(server: &mut Server, action: u16) -> Check {
    let rule = PolicyRule {
        action: ActionId::new(action),
        code: DecisionCode::Allowed,
    };
    Ok(server.runtime.configure_live_policy(DIGEST, rule)?)
}

fn step(mut server: Server, op: &str) -> Check<(Server, String)> {
    let pinned = PinnedAdmissionPolicy::Artifact(DIGEST);
    let mut reply = "-".to_owned();
    match op {
        "allow" => allow(&mut server, 0)?,
        "other" => allow(&mut server, 1)?,
        "stopall" => server.runtime.activate_emergency_deny()?,
        "operator" => {
            server.db.activate_emergency_deny()?;
        }
        "restart" => server = restart(server)?,
        "ask" => reply = ask(&mut server, Taint::Clean, pinned)?,
        "secret" => reply = ask(&mut server, Taint::Secret, pinned)?,
        "unpinned" => reply = ask(&mut server, Taint::Clean, PinnedAdmissionPolicy::Unverified)?,
        _ => return Err("unknown operation".into()),
    }
    let latch = server.db.emergency_deny_state()? == EmergencyDenyState::Active;
    let rows = server
        .db
        .events_for_run_full(RUN)?
        .iter()
        .filter(|row| matches!(row, JournalEvent::PolicyDecisionEvent { .. }))
        .count();
    Ok((server, format!("{reply}|{}|{rows}", u8::from(latch))))
}

#[test]
fn emergency_deny_replays_every_tlc_path() -> Check {
    let rows = include_str!("../../tests/fixtures/emergency_deny.txt");
    assert_eq!(replay(rows, waiting_for_action, step)?, 260);
    Ok(())
}
