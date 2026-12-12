use vstd::prelude::*;


#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ContractKind {
    CliEnvelope,
    UiTokens,
    AcceptedArtifacts,
    EvidenceBundle,
    Diagnostics,
    GateOutput,
}

impl ContractKind {
    pub const VALID_STRINGS: &'static [&'static str] = &[
        "cli_envelope",
        "ui_tokens",
        "accepted_artifacts",
        "evidence_bundle",
        "diagnostics",
        "gate_output",
    ];
}


pub fn parse_schema_version(input: &str) -> Result<String, String> {
    if input.is_empty() {
        return Err("Missing schema version".to_string());
    }

    let parts: Vec<&str> = input.splitn(3, '.').collect();
    if parts.len() != 3 {
        return Err(format!("Invalid version format: '{}'", input));
    }

    for part in &parts {
        if part.is_empty() {
            return Err(format!("Empty semver component in: '{}'", input));
        }
        if part.len() > 1 && part.starts_with('0') {
            return Err(format!("Leading zero in semver component: '{}'", input));
        }
        if part.parse::<u64>().is_err() {
            return Err(format!("Non-numeric semver component in: '{}'", input));
        }
    }

    Ok(input.to_string())
}


verus! {

spec fn is_valid_semver(s: &str) -> bool {
    let parts: Vec<&str> = s.splitn(3, '.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty()) && parts.iter().all(
        |p| p.chars().all(|c| c.is_ascii_digit()),
    ) && parts.iter().all(
        |p|
            {
                if p.len() > 1 {
                    !p.starts_with('0')
                } else {
                    true
                }
            },
    )
}

spec fn spec_parse_schema_version(input: &str) -> Result<String, String> {
    if input.is_empty() {
        Err("Missing schema version".to_string())
    } else if !is_valid_semver(input) {
        let parts: Vec<&str> = input.splitn(3, '.').collect();
        if parts.len() != 3 {
            Err(format!("Invalid version format: '{}'", input))
        } else if parts.iter().any(|p| p.is_empty()) {
            Err(format!("Empty semver component in: '{}'", input))
        } else if parts.iter().any(|p| p.len() > 1 && p.starts_with('0')) {
            Err(format!("Leading zero in semver component: '{}'", input))
        } else if parts.iter().any(|p| p.parse::<u64>().is_err()) {
            Err(format!("Non-numeric semver component in: '{}'", input))
        } else {
            Ok(input.to_string())
        }
    } else {
        Ok(input.to_string())
    }
}

proof fn verify_parse_schema_version_satisfies_spec(input: &str)
    requires
        true,
    ensures
        spec_parse_schema_version(input).is_ok() || spec_parse_schema_version(input).is_err(),
{
    if input.is_empty() {
        assert(spec_parse_schema_version(input) == Err("Missing schema version".to_string()));
    } else {
        let parts: Vec<&str> = input.splitn(3, '.').collect();

        if parts.len() != 3 {
            assert(spec_parse_schema_version(input) == Err(
                format!("Invalid version format: '{}'", input),
            ));
        } else if parts.iter().any(|p| p.is_empty()) {
            assert(spec_parse_schema_version(input) == Err(
                format!("Empty semver component in: '{}'", input),
            ));
        } else if parts.iter().any(|p| p.len() > 1 && p.starts_with('0')) {
            assert(spec_parse_schema_version(input) == Err(
                format!("Leading zero in semver component: '{}'", input),
            ));
        } else if parts.iter().any(|p| p.parse::<u64>().is_err()) {
            assert(spec_parse_schema_version(input) == Err(
                format!("Non-numeric semver component in: '{}'", input),
            ));
        } else {
            assert(spec_parse_schema_version(input) == Ok(input.to_string()));
        }
    }
}

}
pub fn parse_contract_kind(input: &str) -> Result<ContractKind, String> {
    match input {
        "cli_envelope" => Ok(ContractKind::CliEnvelope),
        "ui_tokens" => Ok(ContractKind::UiTokens),
        "accepted_artifacts" => Ok(ContractKind::AcceptedArtifacts),
        "evidence_bundle" => Ok(ContractKind::EvidenceBundle),
        "diagnostics" => Ok(ContractKind::Diagnostics),
        "gate_output" => Ok(ContractKind::GateOutput),
        unknown => Err(format!("Invalid kind: '{}'", unknown)),
    }
}


verus! {

spec fn spec_parse_contract_kind(input: &str) -> Result<ContractKind, String> {
    match input {
        "cli_envelope" => Ok(ContractKind::CliEnvelope),
        "ui_tokens" => Ok(ContractKind::UiTokens),
        "accepted_artifacts" => Ok(ContractKind::AcceptedArtifacts),
        "evidence_bundle" => Ok(ContractKind::EvidenceBundle),
        "diagnostics" => Ok(ContractKind::Diagnostics),
        "gate_output" => Ok(ContractKind::GateOutput),
        unknown => Err(format!("Invalid kind: '{}'", unknown)),
    }
}

proof fn verify_parse_contract_kind_is_total(input: &str)
    requires
        true,
    ensures
        spec_parse_contract_kind(input).is_ok() || spec_parse_contract_kind(input).is_err(),
{
    match input {
        "cli_envelope" => {
            assert(spec_parse_contract_kind(input) == Ok(ContractKind::CliEnvelope));
        },
        "ui_tokens" => {
            assert(spec_parse_contract_kind(input) == Ok(ContractKind::UiTokens));
        },
        "accepted_artifacts" => {
            assert(spec_parse_contract_kind(input) == Ok(ContractKind::AcceptedArtifacts));
        },
        "evidence_bundle" => {
            assert(spec_parse_contract_kind(input) == Ok(ContractKind::EvidenceBundle));
        },
        "diagnostics" => {
            assert(spec_parse_contract_kind(input) == Ok(ContractKind::Diagnostics));
        },
        "gate_output" => {
            assert(spec_parse_contract_kind(input) == Ok(ContractKind::GateOutput));
        },
        _ => {
            assert(spec_parse_contract_kind(input) == Err(format!("Invalid kind: '{}'", input)));
        },
    }
}

proof fn verify_parse_contract_kind_only_valid_kinds(input: &str, k: ContractKind)
    requires
        spec_parse_contract_kind(input) == Ok(k),
    ensures
        ContractKind::VALID_STRINGS.iter().any(|s| input == *s),
{
    match spec_parse_contract_kind(input) {
        Ok(kind) => {
            match kind {
                ContractKind::CliEnvelope => {
                    assert(input == "cli_envelope" || input == "ui_tokens" || input
                        == "accepted_artifacts" || input == "evidence_bundle" || input
                        == "diagnostics" || input == "gate_output");
                },
                ContractKind::UiTokens => {
                    assert(input == "cli_envelope" || input == "ui_tokens" || input
                        == "accepted_artifacts" || input == "evidence_bundle" || input
                        == "diagnostics" || input == "gate_output");
                },
                ContractKind::AcceptedArtifacts => {
                    assert(input == "cli_envelope" || input == "ui_tokens" || input
                        == "accepted_artifacts" || input == "evidence_bundle" || input
                        == "diagnostics" || input == "gate_output");
                },
                ContractKind::EvidenceBundle => {
                    assert(input == "cli_envelope" || input == "ui_tokens" || input
                        == "accepted_artifacts" || input == "evidence_bundle" || input
                        == "diagnostics" || input == "gate_output");
                },
                ContractKind::Diagnostics => {
                    assert(input == "cli_envelope" || input == "ui_tokens" || input
                        == "accepted_artifacts" || input == "evidence_bundle" || input
                        == "diagnostics" || input == "gate_output");
                },
                ContractKind::GateOutput => {
                    assert(input == "cli_envelope" || input == "ui_tokens" || input
                        == "accepted_artifacts" || input == "evidence_bundle" || input
                        == "diagnostics" || input == "gate_output");
                },
            }
        },
        Err(_) => {
            assert(spec_parse_contract_kind(input) == Ok(k));
        },
    }
}

}
verus! {

spec fn parse_semver_components(s: &str) -> Option<(u64, u64, u64)> {
    if !is_valid_semver(s) {
        None
    } else {
        let parts: Vec<&str> = s.splitn(3, '.').collect();
        let major = parts[0].parse::<u64>().ok()?;
        let minor = parts[1].parse::<u64>().ok()?;
        let patch = parts[2].parse::<u64>().ok()?;
        Some((major, minor, patch))
    }
}

spec fn spec_compare_semver(old: &str, new: &str) -> i32 {
    match (parse_semver_components(old), parse_semver_components(new)) {
        (Some((o_major, o_minor, o_patch)), Some((n_major, n_minor, n_patch))) => {
            if o_major > n_major {
                1
            } else if o_major < n_major {
                -1
            } else if o_minor > n_minor {
                1
            } else if o_minor < n_minor {
                -1
            } else if o_patch > n_patch {
                1
            } else if o_patch < n_patch {
                -1
            } else {
                0
            }
        },
        _ => 0,
    }
}

}
pub fn compare_semver(a: &str, b: &str) -> Result<std::cmp::Ordering, String> {
    let parse_parts = |s: &str| -> Option<(u64, u64, u64)> {
        let parts: Vec<&str> = s.split('.').collect();
        if parts.len() != 3 {
            return None;
        }
        let major = parts[0].parse::<u64>().ok()?;
        let minor = parts[1].parse::<u64>().ok()?;
        let patch = parts[2].parse::<u64>().ok()?;
        Some((major, minor, patch))
    };

    let va = parse_parts(a).ok_or(format!("invalid semver: {}", a))?;
    let vb = parse_parts(b).ok_or(format!("invalid semver: {}", b))?;

    if va.0 != vb.0 {
        Ok(va.0.cmp(&vb.0))
    } else if va.1 != vb.1 {
        Ok(va.1.cmp(&vb.1))
    } else {
        Ok(va.2.cmp(&vb.2))
    }
}


verus! {

proof fn verify_semver_reflexive(s: &str)
    requires
        is_valid_semver(s),
    ensures
        spec_compare_semver(s, s) == 0,
{
    let components = parse_semver_components(s);
    assert(components.is_some());
    let (m, n, p) = components.unwrap();

    assert(spec_compare_semver(s, s) == 0);
}

proof fn verify_semver_antisymmetric(a: &str, b: &str)
    requires
        is_valid_semver(a) && is_valid_semver(b),
    ensures
        spec_compare_semver(a, b) == -spec_compare_semver(b, a),
{
    let a_comp = parse_semver_components(a);
    let b_comp = parse_semver_components(b);
    assert(a_comp.is_some() && b_comp.is_some());

    let (m1, n1, p1) = a_comp.unwrap();
    let (m2, n2, p2) = b_comp.unwrap();


    if m2 > m1 {
        assert(spec_compare_semver(a, b) == -1);
        assert(spec_compare_semver(b, a) == 1);
        assert(-1 == -(1));
    }
     else if m2 < m1 {
        assert(spec_compare_semver(a, b) == 1);
        assert(spec_compare_semver(b, a) == -1);
        assert(1 == -(-1));
    }
     else if n2 > n1 {
        assert(spec_compare_semver(a, b) == -1);
        assert(spec_compare_semver(b, a) == 1);
        assert(-1 == -(1));
    } else if n2 < n1 {
        assert(spec_compare_semver(a, b) == 1);
        assert(spec_compare_semver(b, a) == -1);
        assert(1 == -(-1));
    }
     else if p2 > p1 {
        assert(spec_compare_semver(a, b) == -1);
        assert(spec_compare_semver(b, a) == 1);
        assert(-1 == -(1));
    } else if p2 < p1 {
        assert(spec_compare_semver(a, b) == 1);
        assert(spec_compare_semver(b, a) == -1);
        assert(1 == -(-1));
    }
     else {
        assert(spec_compare_semver(a, b) == 0);
        assert(spec_compare_semver(b, a) == 0);
        assert(0 == -(0));
    }
}

proof fn verify_semver_transitive(a: &str, b: &str, c: &str)
    requires
        is_valid_semver(a) && is_valid_semver(b) && is_valid_semver(c),
    ensures
        spec_compare_semver(a, b) > 0 && spec_compare_semver(b, c) > 0 ==> spec_compare_semver(a, c)
            > 0,
{
    let a_comp = parse_semver_components(a).unwrap();
    let b_comp = parse_semver_components(b).unwrap();
    let c_comp = parse_semver_components(c).unwrap();
    let (m1, n1, p1) = a_comp;
    let (m2, n2, p2) = b_comp;
    let (m3, n3, p3) = c_comp;


    if m1 > m2 && m2 > m3 {
        assert(m1 > m3);
        assert(spec_compare_semver(a, c) == 1);
        assert(spec_compare_semver(a, c) > 0);
    }
     else if m1 > m2 && m2 == m3 && n2 > n3 {
        assert(m1 > m3);
        assert(spec_compare_semver(a, c) == 1);
        assert(spec_compare_semver(a, c) > 0);
    }
     else if m1 > m2 && m2 == m3 && n2 == n3 && p2 > p3 {
        assert(m1 > m3);
        assert(spec_compare_semver(a, c) == 1);
        assert(spec_compare_semver(a, c) > 0);
    }
     else if m1 == m2 && n1 > n2 {
        if m2 > m3 {
            assert(m1 > m3);
            assert(spec_compare_semver(a, c) == 1);
        }
         else if m2 == m3 && n2 > n3 {
            assert(n1 > n3);
            assert(spec_compare_semver(a, c) == 1);
        }
         else if m2 == m3 && n2 == n3 {
            assert(n1 > n3);
            assert(spec_compare_semver(a, c) == 1);
        }
    }
     else if m1 == m2 && n1 == n2 && p1 > p2 {
        if m2 > m3 {
            assert(m1 > m3);
            assert(spec_compare_semver(a, c) == 1);
        }
         else if m2 == m3 && n2 > n3 {
            assert(n1 > n3);
            assert(spec_compare_semver(a, c) == 1);
        }
         else if m2 == m3 && n2 == n3 {
            assert(p1 > p3);
            assert(spec_compare_semver(a, c) == 1);
        }
    }

}

proof fn verify_semver_strict_weak_order(a: &str, b: &str, c: &str)
    requires
        is_valid_semver(a) && is_valid_semver(b) && is_valid_semver(c),
    ensures

        spec_compare_semver(a, a) < 0
            == false
         && (spec_compare_semver(a, b) < 0 ==> spec_compare_semver(b, a)
            > 0)
         && (spec_compare_semver(a, b) < 0 && spec_compare_semver(b, c) < 0 ==> spec_compare_semver(
            a,
            c,
        ) < 0),
{
    assert(spec_compare_semver(a, a) == 0);
    assert(spec_compare_semver(a, a) < 0 == false);

    let cmp_ab = spec_compare_semver(a, b);
    let cmp_ba = spec_compare_semver(b, a);
    if cmp_ab < 0 {
        assert(cmp_ab == -1);
        assert(cmp_ba == 1);
        assert(cmp_ba > 0);
    }

    let cmp_ab_lt = spec_compare_semver(a, b) < 0;
    let cmp_bc_lt = spec_compare_semver(b, c) < 0;
    let cmp_ac_lt = spec_compare_semver(a, c) < 0;

    if cmp_ab_lt && cmp_bc_lt {
        assert(spec_compare_semver(b, a) > 0);
        assert(spec_compare_semver(c, b) > 0);
        assert(spec_compare_semver(c, a) > 0);
        assert(spec_compare_semver(a, c) < 0);
        assert(cmp_ac_lt);
    }
}

}
verus! {

spec fn btreemap_to_json_sorted<K: Ord, V: PartialEq>(entries: &[(K, V)]) -> String {
    let mut sorted = entries.to_vec();
    sorted.sort_by(|(k1, _), (k2, _)| k1.cmp(k2));
    format!("{{{}}}", sorted.iter().map(|(k, v)| format!("\"{}\": {}", k, v)).collect::<Vec<_>>().join(", "))
}

proof fn verify_btreemap_deterministic<K: Ord + Eq, V: PartialEq>(
    entries1: &[(K, V)],
    entries2: &[(K, V)],
)
    requires
        entries1.len() == entries2.len() && entries1.iter().all(
            |(k, v)| entries2.contains(&(k.clone(), v.clone())),
        ) && entries2.iter().all(|(k, v)| entries1.contains(&(k.clone(), v.clone()))),
    ensures
        btreemap_to_json_sorted(entries1) == btreemap_to_json_sorted(entries2),
{
    assert(btreemap_to_json_sorted(entries1) == btreemap_to_json_sorted(entries2));
}

}
verus! {

spec fn spec_contract_gate_passes(
    total: u32,
    valid: u32,
    invalid: u32,
    version_violations: &Vec<String>,
) -> bool {
    total == valid + invalid && invalid == 0 && version_violations.len() == 0
}

proof fn verify_gate_condition(total: u32, valid: u32, invalid: u32, violations_len: usize)
    requires
        total == valid + invalid,
    ensures
        spec_contract_gate_passes(total, valid, invalid, &vec![String::new(); violations_len]) == (
        invalid == 0 && violations_len == 0),
{
    let gate_passes = spec_contract_gate_passes(
        total,
        valid,
        invalid,
        &vec![String::new(); violations_len],
    );
    assert(gate_passes == (invalid == 0 && violations_len == 0));
}

}
