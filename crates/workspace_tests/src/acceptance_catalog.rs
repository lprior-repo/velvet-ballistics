#![forbid(unsafe_code)]

use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scenario {
    pub id: &'static str,
    pub master_behavior: &'static str,
    pub given: &'static str,
    pub when: &'static str,
    pub then: &'static str,
    pub public_surface: &'static str,
    pub fixture: &'static str,
    pub expected_outcome: Option<&'static str>,
    pub expected_error: Option<&'static str>,
    pub durability_profile: &'static str,
    pub related_bead: &'static str,
    pub executable_evidence_target: Option<&'static str>,
    pub deferred_follow_up_bead: Option<&'static str>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CatalogValidationError {
    EmptyCatalog,
    MissingGivenWhenThen { scenario_id: String },
    MissingExactAssertion { scenario_id: String },
    MissingEvidenceDisposition { scenario_id: String },
    ConflictingEvidenceDisposition { scenario_id: String },
    InvalidExecutableEvidenceTarget { scenario_id: String },
    InvalidDeferredFollowUpBead { scenario_id: String },
    PrivateSurface { scenario_id: String },
    SharedFixture { scenario_id: String },
    DuplicateScenarioId { scenario_id: String },
}

mod scenarios;

use scenarios::SCENARIOS;

const VALIDATION_TESTS: &str =
    "crates/workspace_tests/tests/vb_test_validate_policy_enforce_behavior.rs";

pub fn catalog() -> &'static [Scenario] {
    SCENARIOS
}

pub fn validate_catalog(scenarios: &[Scenario]) -> Result<(), CatalogValidationError> {
    if scenarios.is_empty() {
        return Err(CatalogValidationError::EmptyCatalog);
    }

    let mut seen = BTreeSet::new();
    for scenario in scenarios {
        validate_scenario(*scenario, &mut seen)?;
    }

    Ok(())
}

fn validate_scenario(
    scenario: Scenario,
    seen: &mut BTreeSet<&'static str>,
) -> Result<(), CatalogValidationError> {
    if scenario.given.is_empty() || scenario.when.is_empty() || scenario.then.is_empty() {
        return Err(CatalogValidationError::MissingGivenWhenThen {
            scenario_id: scenario.id.to_owned(),
        });
    }

    if scenario.expected_outcome.is_none() && scenario.expected_error.is_none() {
        return Err(CatalogValidationError::MissingExactAssertion {
            scenario_id: scenario.id.to_owned(),
        });
    }

    if scenario.public_surface.contains("private") || scenario.public_surface.contains("helper") {
        return Err(CatalogValidationError::PrivateSurface {
            scenario_id: scenario.id.to_owned(),
        });
    }

    if !scenario.fixture.contains("isolated") {
        return Err(CatalogValidationError::SharedFixture {
            scenario_id: scenario.id.to_owned(),
        });
    }

    if !seen.insert(scenario.id) {
        return Err(CatalogValidationError::DuplicateScenarioId {
            scenario_id: scenario.id.to_owned(),
        });
    }

    match (
        scenario.executable_evidence_target,
        scenario.deferred_follow_up_bead,
    ) {
        (None, None) => Err(CatalogValidationError::MissingEvidenceDisposition {
            scenario_id: scenario.id.to_owned(),
        }),
        (Some(_), Some(_)) => Err(CatalogValidationError::ConflictingEvidenceDisposition {
            scenario_id: scenario.id.to_owned(),
        }),
        (Some(target), None) => validate_executable_target(scenario, target),
        (None, Some(bead)) => validate_deferred_follow_up(scenario, bead),
    }
}

fn validate_executable_target(
    scenario: Scenario,
    target: &'static str,
) -> Result<(), CatalogValidationError> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join(target);
    let rust_test = target.starts_with("crates/workspace_tests/tests/") && target.ends_with(".rs");
    let report = target.starts_with(".evidence/") && target.ends_with(".md");
    if !target
        .split('/')
        .any(|part| matches!(part, "" | "." | ".."))
        && path.is_file()
        && (rust_test
            || report
                && std::fs::read_to_string(path)
                    .is_ok_and(|body| evidence_matches(scenario, target, &body)))
    {
        return Ok(());
    }
    Err(CatalogValidationError::InvalidExecutableEvidenceTarget {
        scenario_id: scenario.id.to_owned(),
    })
}

fn evidence_matches(row: Scenario, target: &str, body: &str) -> bool {
    if row.id == "BDD-KYYF-007" {
        let prefix = format!(
            "| {} | {} | {} | {} | {} | {target} | bead {} / ",
            row.id, row.given, row.when, row.then, row.public_surface, row.related_bead
        );
        return body.lines().any(|line| line.starts_with(&prefix));
    }
    let Some((headers, observations)) = body.split_once("\nraw_observation_summary:\n") else {
        return false;
    };
    !observations.trim().is_empty() && headers_match(row, target, headers)
}

fn headers_match(row: Scenario, target: &str, headers: &str) -> bool {
    let result = match row.id {
        "BDD-KYYF-001" => "normalized digest",
        "BDD-KYYF-002" => "normalized replay digest",
        "BDD-KYYF-003" => "ReplayPolicyBlocked",
        "BDD-KYYF-004" => "ReplayDigestMismatch",
        _ => return false,
    };
    [
        ("then: ", result),
        ("normalized_digest_or_mismatch: ", result),
        ("bead: ", row.related_bead),
        ("scenario_id: ", row.id),
        ("public_surface: ", row.public_surface),
        ("evidence_artifact: ", target),
    ]
    .into_iter()
    .all(|(key, value)| {
        headers
            .lines()
            .filter_map(|line| line.strip_prefix(key))
            .eq([value])
    })
}

fn validate_deferred_follow_up(
    scenario: Scenario,
    bead: &'static str,
) -> Result<(), CatalogValidationError> {
    if bead.starts_with("vb-") && bead == scenario.related_bead {
        Ok(())
    } else {
        Err(CatalogValidationError::InvalidDeferredFollowUpBead {
            scenario_id: scenario.id.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_scenario(id: &'static str) -> Scenario {
        Scenario {
            id,
            master_behavior: "test behavior",
            given: "a scenario",
            when: "the catalog gate validates it",
            then: "the scenario is accepted",
            public_surface: "workspace test boundary",
            fixture: "isolated fixture",
            expected_outcome: Some("accepted"),
            expected_error: None,
            durability_profile: "none",
            related_bead: "vb-hs9m",
            executable_evidence_target: Some(
                "crates/workspace_tests/tests/vb_hxm0_acceptance_catalog.rs",
            ),
            deferred_follow_up_bead: None,
        }
    }

    #[test]
    fn validate_catalog_valid() {
        let scenarios = &[valid_scenario("CAT-001"), valid_scenario("CAT-002")];
        assert_eq!(validate_catalog(scenarios), Ok(()));
    }

    #[test]
    fn validate_catalog_duplicate_id() {
        let scenarios = &[valid_scenario("CAT-DUP"), valid_scenario("CAT-DUP")];
        assert_eq!(
            validate_catalog(scenarios),
            Err(CatalogValidationError::DuplicateScenarioId {
                scenario_id: "CAT-DUP".to_owned(),
            })
        );
    }

    #[test]
    fn validate_catalog_missing_gwt() {
        let mut s1 = valid_scenario("CAT-MISS-GIVEN");
        s1.given = "";
        assert_eq!(
            validate_catalog(&[s1]),
            Err(CatalogValidationError::MissingGivenWhenThen {
                scenario_id: "CAT-MISS-GIVEN".to_owned(),
            })
        );

        let mut s2 = valid_scenario("CAT-MISS-WHEN");
        s2.when = "";
        assert_eq!(
            validate_catalog(&[s2]),
            Err(CatalogValidationError::MissingGivenWhenThen {
                scenario_id: "CAT-MISS-WHEN".to_owned(),
            })
        );

        let mut s3 = valid_scenario("CAT-MISS-THEN");
        s3.then = "";
        assert_eq!(
            validate_catalog(&[s3]),
            Err(CatalogValidationError::MissingGivenWhenThen {
                scenario_id: "CAT-MISS-THEN".to_owned(),
            })
        );
    }

    #[test]
    fn validate_catalog_missing_assertion() {
        let mut scenario = valid_scenario("CAT-MISS-ASSERT");
        scenario.expected_outcome = None;
        scenario.expected_error = None;
        assert_eq!(
            validate_catalog(&[scenario]),
            Err(CatalogValidationError::MissingExactAssertion {
                scenario_id: "CAT-MISS-ASSERT".to_owned(),
            })
        );
    }

    #[test]
    fn incomplete_observations_cannot_close_a_scenario() -> Result<(), String> {
        let row = *catalog()
            .iter()
            .find(|row| row.id == "BDD-KYYF-001")
            .ok_or("scenario")?;
        let target = row.executable_evidence_target.ok_or("target")?;
        let body = format!(
            "bead: vb-kyyf\nscenario_id: BDD-KYYF-001\npublic_surface: vb_runtime public API\nevidence_artifact: {target}\nthen: normalized digest\nnormalized_digest_or_mismatch: normalized digest\nraw_observation_summary:\n"
        );
        crate::ensure!(!evidence_matches(row, target, "catalog evidence fixture\n"))?;
        crate::ensure!(!evidence_matches(row, target, &body))?;
        let complete = format!("{body}comparison=Ok\n");
        crate::ensure!(evidence_matches(row, target, &complete))?;
        crate::ensure!(!evidence_matches(
            row,
            target,
            &complete.replace("normalized digest", "ReplayPolicyBlocked")
        ))?;
        Ok(())
    }
}
