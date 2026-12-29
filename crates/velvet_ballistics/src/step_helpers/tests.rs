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

proptest::proptest! {
    #[test]
    fn step_input_requires_one_complete_frame(
        numbers in proptest::collection::vec(proptest::arbitrary::any::<i64>(), 0..9),
        suffix in proptest::collection::vec(proptest::arbitrary::any::<u8>(), 1..17),
    ) {
        let slots: Vec<_> = numbers.into_iter().map(vb_core::SlotValue::I64).collect();
        let payload = postcard::to_allocvec(&slots)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
        proptest::prop_assert_eq!(decode_step_inputs(&payload, OutputFormat::Text), Ok(slots.into_boxed_slice()));
        let refused = Err::<Box<[vb_core::SlotValue]>, _>(std::process::ExitCode::from(CliExitCode::ValidationFailed));
        // Zero bytes is the CLI's explicit no-input case, not a truncated frame.
        for end in 1..payload.len() {
            let prefix = payload.get(..end).ok_or_else(|| proptest::test_runner::TestCaseError::fail("invalid prefix"))?;
            proptest::prop_assert_eq!(&decode_step_inputs(prefix, OutputFormat::Text), &refused, "cut at {}", end);
        }
        // A second valid frame (including an encoded empty list) is still trailing data.
        for extra in [suffix.as_slice(), payload.as_slice(), &[0]] {
            let trailing = [payload.as_slice(), extra].concat();
            proptest::prop_assert_eq!(&decode_step_inputs(&trailing, OutputFormat::Text), &refused);
        }
    }
}
