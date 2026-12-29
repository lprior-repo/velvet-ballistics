//! Every fuzz body runs on the inputs that once crashed a target and on some boundary
//! inputs, and the reactor body on generated sessions. This needs no libFuzzer.
use proptest::prelude::*;
use std::path::Path;

type Body = (&'static str, fn(&[u8]));

const BODIES: &[Body] = &[
    (
        "fuzz_accepted_artifact_decode",
        fuzz_lib::fuzz_accepted_artifact_decode,
    ),
    (
        "fuzz_accepted_artifact_envelope_qi37_4_2",
        fuzz_lib::fuzz_accepted_artifact_envelope_qi37_4_2,
    ),
    ("fuzz_accessor_traversal", fuzz_lib::fuzz_accessor_traversal),
    ("fuzz_action_tracker", fuzz_lib::fuzz_action_tracker),
    ("fuzz_admission_flow", fuzz_lib::fuzz_admission_flow),
    ("fuzz_admission_fuzz", fuzz_lib::fuzz_admission_fuzz),
    (
        "fuzz_admission_input_surface",
        fuzz_lib::fuzz_admission_input_surface,
    ),
    (
        "fuzz_binary_payload_boundary",
        fuzz_lib::fuzz_binary_payload_boundary,
    ),
    ("fuzz_budget_compute", fuzz_lib::fuzz_budget_compute),
    (
        "fuzz_capability_contract_schema",
        fuzz_lib::fuzz_capability_contract_schema,
    ),
    (
        "fuzz_capability_name_schema",
        fuzz_lib::fuzz_capability_name_schema,
    ),
    (
        "fuzz_collect_page_pagination",
        fuzz_lib::fuzz_collect_page_pagination,
    ),
    (
        "fuzz_compile_source_ast_marks",
        fuzz_lib::fuzz_compile_source_ast_marks,
    ),
    ("fuzz_compiled_ir", fuzz_lib::fuzz_compiled_ir),
    (
        "fuzz_diagnostic_code_from_str",
        fuzz_lib::fuzz_diagnostic_code_from_str,
    ),
    (
        "fuzz_diagnostic_from_error",
        fuzz_lib::fuzz_diagnostic_from_error,
    ),
    ("fuzz_digest_coherence", fuzz_lib::fuzz_digest_coherence),
    ("fuzz_expr_bytecode", fuzz_lib::fuzz_expr_bytecode),
    ("fuzz_expr_eval", fuzz_lib::fuzz_expr_eval),
    ("fuzz_expression", fuzz_lib::fuzz_expression),
    (
        "fuzz_external_input_adapter_boundary",
        fuzz_lib::fuzz_external_input_adapter_boundary,
    ),
    ("fuzz_extract_terminal", fuzz_lib::fuzz_extract_terminal),
    ("fuzz_generated_compare", fuzz_lib::fuzz_generated_compare),
    ("fuzz_ipc_decode", fuzz_lib::fuzz_ipc_decode),
    ("fuzz_ipc_frame", fuzz_lib::fuzz_ipc_frame),
    ("fuzz_ipc_frame_boundary", fuzz_lib::fuzz_ipc_frame_boundary),
    ("fuzz_ipc_reactor", fuzz_lib::fuzz_ipc_reactor),
    ("fuzz_journal_event", fuzz_lib::fuzz_journal_event),
    (
        "fuzz_readback_family_set",
        fuzz_lib::fuzz_readback_family_set,
    ),
    ("fuzz_recovery_decode", fuzz_lib::fuzz_recovery_decode),
    ("fuzz_checkpoint_replay", fuzz_lib::fuzz_checkpoint_replay),
    ("fuzz_recovery_image", fuzz_lib::fuzz_recovery_image),
    ("fuzz_replay_events", fuzz_lib::fuzz_replay_events),
    ("fuzz_resource_budget", fuzz_lib::fuzz_resource_budget),
    (
        "fuzz_slot_value_roundtrip",
        fuzz_lib::fuzz_slot_value_roundtrip,
    ),
    ("fuzz_span_bridge", fuzz_lib::fuzz_span_bridge),
    ("fuzz_step_budget_new", fuzz_lib::fuzz_step_budget_new),
    (
        "fuzz_storage_envelope_boundary",
        fuzz_lib::fuzz_storage_envelope_boundary,
    ),
    (
        "fuzz_strict_artifact_decoder",
        fuzz_lib::fuzz_strict_artifact_decoder,
    ),
    (
        "fuzz_strict_yaml_profile",
        fuzz_lib::fuzz_strict_yaml_profile,
    ),
    ("fuzz_taint_propagation", fuzz_lib::fuzz_taint_propagation),
    (
        "fuzz_vb_qi37_12_persisted_payload_decode",
        fuzz_lib::fuzz_vb_qi37_12_persisted_payload_decode,
    ),
    ("fuzz_vb_storage_codec", fuzz_lib::fuzz_vb_storage_codec),
    ("fuzz_verifier_gates", fuzz_lib::fuzz_verifier_gates),
    ("fuzz_yaml_events", fuzz_lib::fuzz_yaml_events),
];

fn regressions() -> Result<Vec<Vec<u8>>, Box<dyn std::error::Error>> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("regressions");
    let mut inputs = Vec::new();
    for entry in std::fs::read_dir(directory)? {
        inputs.push(std::fs::read(entry?.path())?);
    }
    Ok(inputs)
}

#[test]
fn every_body_survives_the_known_crashes_and_boundary_inputs()
-> Result<(), Box<dyn std::error::Error>> {
    let mut inputs = regressions()?;
    assert!(inputs.len() >= 4, "the saved crashes are missing");
    for length in [0, 1, 7, 8, 63, 64, 512] {
        inputs.push(vec![0x00; length]);
        inputs.push(vec![0xFF; length]);
        inputs.push((0..=u8::MAX).cycle().take(length).collect());
    }
    let mut failed = Vec::new();
    for (name, body) in BODIES {
        let failing = inputs
            .iter()
            .find(|input| std::panic::catch_unwind(|| body(input)).is_err());
        failed.extend(failing.map(|input| format!("{name} fails for {input:02X?}")));
    }
    assert_eq!(failed, Vec::<String>::new());
    Ok(())
}

fn stored_images() -> Result<Vec<Vec<u8>>, Box<dyn std::error::Error>> {
    let recorded = include_str!("../../crates/vb_runtime/tests/fixtures/checkpoint/images.txt");
    let mut images = Vec::new();
    for line in recorded.lines() {
        let (_, digits) = line.split_once(' ').ok_or("no image")?;
        let bytes: Result<Vec<u8>, _> = (0..digits.len() / 2)
            .map(|at| u8::from_str_radix(&digits[2 * at..2 * at + 2], 16))
            .collect();
        images.push(bytes?);
    }
    Ok(images)
}

/// The body seals what it gets, so each change is read behind a good digest.
#[test]
fn a_stored_recovery_survives_every_changed_bit_and_every_cut()
-> Result<(), Box<dyn std::error::Error>> {
    let images = stored_images()?;
    assert!(images.len() >= 4, "the recorded images are missing");
    for image in &images {
        assert!(vb_runtime::runtime::RunImage::load(image).is_ok());
        let body =
            vb_runtime::recovery::image::open(image).map_err(|error| format!("{error:?}"))?;
        for at in 0..body.len() {
            fuzz_lib::fuzz_recovery_image(&body[..at]);
            for bit in 0..8 {
                let mut changed = body.to_vec();
                changed[at] ^= 1 << bit;
                fuzz_lib::fuzz_recovery_image(&changed);
            }
        }
    }
    Ok(())
}

fn step() -> impl Strategy<Value = Vec<u8>> {
    (0u8..8, prop::collection::vec(any::<u8>(), 0..48)).prop_map(|(control, bytes)| {
        let length = u8::try_from(bytes.len()).unwrap_or(0);
        [control, length].into_iter().chain(bytes).collect()
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn the_server_outlives_every_session(steps in prop::collection::vec(step(), 0..24)) {
        fuzz_lib::fuzz_ipc_reactor(&steps.concat());
    }
}
