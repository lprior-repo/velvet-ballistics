#![forbid(unsafe_code)]
//! Stored runs name their plan by this digest. Compiler work must not move it.

fn digest(source: &[u8]) -> Result<String, String> {
    let plan = vb_compile::compile_workflow(source).map_err(|error| format!("{error:?}"))?;
    let bytes = plan.digest().as_bytes();
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

const ARITHMETIC: &[u8] = b"version: velvet-ballistics/v1
name: arithmetic
when:
  manual: {}
inputs:
  a:
    is: number
  b:
    is: number
steps:
  - id: quotient
    set:
      output: q
      value: \"$input.a / $input.b\"
  - id: both
    set:
      output: r
      value: \"$q > 1 and ($input.a >= 2 or not ($input.b == 3))\"
  - id: done
    finish:
      result: r
";

#[test]
fn yaml_plan_digests_are_unchanged() -> Result<(), String> {
    let cases: [(&str, &[u8], &str); 4] = [
        (
            "minimal",
            include_bytes!("../../../examples/minimal.yaml"),
            "acdbcb6a72ae08a17cc92496ef09b9c02604dfd56083ee5a2cda25ae26c6c917",
        ),
        (
            "branching",
            include_bytes!("../../../examples/branching.yaml"),
            "dab234914031a75306d5d52f4cc9d6d470e8fb2ad2c6f922a847eba3e0712982",
        ),
        (
            "webhook_approval",
            include_bytes!("../../../examples/webhook_approval.yaml"),
            "54083ea2e7e325fabd4feac9a06a61181761709603cf9608493a615603f8eea9",
        ),
        (
            "arithmetic",
            ARITHMETIC,
            "13fff4b09edb5a3542e4eb8d692451a484d6c98ada815569ac095db11e8ed6d9",
        ),
    ];
    let actual = cases
        .iter()
        .map(|(name, source, _)| Ok((*name, digest(source)?)))
        .collect::<Result<Vec<_>, String>>()?;
    let stored: Vec<_> = cases
        .iter()
        .map(|(name, _, hash)| (*name, (*hash).to_owned()))
        .collect();
    assert_eq!(actual, stored);
    Ok(())
}
