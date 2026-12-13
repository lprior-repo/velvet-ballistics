#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    fuzz_canonical_digest_ask(data);
});

fn fuzz_canonical_digest_ask(data: &[u8]) {
    let prompt = match std::str::from_utf8(data) {
        Ok(s) => s.to_string(),
        Err(_) => String::from_utf8_lossy(data).into_owned(),
    };

    let prompt: String = prompt.chars().take(4096).collect();

    let timeout: Option<String> = data.first().copied().and_then(|b| match b {
        0 => None,
        1 => Some(String::new()),
        _ => {
            if data.len() > 1 {
                let timeout_bytes = data.get(1..)?;
                let timeout_str = String::from_utf8_lossy(timeout_bytes).into_owned();
                let bounded: String = timeout_str.chars().take(256).collect();
                if bounded.is_empty() {
                    None
                } else {
                    Some(bounded)
                }
            } else {
                None
            }
        }
    });

    use vb_compile::{StepAst, StepPrimitive, TriggerAst, WorkflowSource, WorkflowSourceParts};

    let steps = vec![StepAst {
        id: "fuzz_ask".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Ask {
            prompt: prompt.clone(),
            timeout: timeout.clone(),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }];

    let source = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        WorkflowSource::new(WorkflowSourceParts {
            version: "velvet-ballistics/v1".to_string(),
            name: "fuzz_workflow".to_string(),
            trigger: TriggerAst::Manual,
            inputs: vec![],
            vars: vec![],
            secrets: vec![],
            steps,
            result: None,
            examples: vec![],
        })
    })) {
        Ok(s) => s,
        Err(_) => return,
    };

    use vb_compile::canonical_digest;

    let digest_first = match canonical_digest(&source) {
        Ok(d) => d,
        Err(_) => return,
    };

    let digest_second = match canonical_digest(&source) {
        Ok(digest) => digest,
        Err(_) => return,
    };

    assert_eq!(
        digest_first, digest_second,
        "PO-FUZZ-001 violated: canonical_digest non-deterministic for fuzz input"
    );

    assert_eq!(
        digest_first.as_bytes().len(),
        32,
        "PO-FUZZ-001 violated: WorkflowDigest has wrong byte length"
    );
}
