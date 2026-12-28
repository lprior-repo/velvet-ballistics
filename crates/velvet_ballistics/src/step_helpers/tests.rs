use super::decode_step_inputs;
use crate::app_impl::prelude::CliExitCode;
use crate::args::types::OutputFormat;

fn assert_validation_failed(code: std::process::ExitCode) {
    assert_eq!(
        code,
        std::process::ExitCode::from(CliExitCode::ValidationFailed)
    );
}

#[test]
fn step_input_rejects_trailing_bytes() -> Result<(), Box<dyn std::error::Error>> {
    let payload = postcard::to_allocvec(&Box::<[vb_core::SlotValue]>::from([
        vb_core::SlotValue::I64(7),
    ]))?;
    let mut trailing = payload;
    trailing.push(0xFF);
    let result = decode_step_inputs(&trailing, OutputFormat::Text);
    assert!(result.is_err());
    if let Err(code) = result {
        assert_validation_failed(code);
    }
    Ok(())
}

#[test]
fn step_input_accepts_exact_payload() -> Result<(), Box<dyn std::error::Error>> {
    let payload = postcard::to_allocvec(&Box::<[vb_core::SlotValue]>::from([
        vb_core::SlotValue::I64(7),
    ]))?;
    let values = decode_step_inputs(&payload, OutputFormat::Text);
    assert!(values.is_ok());
    if let Ok(values) = values {
        assert_eq!(values.as_ref(), [vb_core::SlotValue::I64(7)]);
    }
    Ok(())
}

#[test]
fn step_input_accepts_empty_payload() -> Result<(), Box<dyn std::error::Error>> {
    let values = decode_step_inputs(&[], OutputFormat::Text);
    assert!(values.is_ok());
    if let Ok(values) = values {
        assert!(values.is_empty());
    }
    Ok(())
}
