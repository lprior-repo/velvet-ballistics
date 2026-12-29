use super::{BehaviorEvidence, CaseEvidence, LabelEvidence};

pub(super) struct LoopLabels {
    binding: String,
    values: Vec<String>,
}

pub(super) fn label_evidence(line: &str, labels: Option<&LoopLabels>) -> LabelEvidence {
    let Some(labels) = labels else {
        return LabelEvidence::Absent;
    };
    if line.contains("//") {
        return LabelEvidence::Absent;
    }
    let Some((_, message)) = line.split_once("\"behavior=") else {
        return LabelEvidence::Absent;
    };
    let Some((behavior, case)) = message.split_once("; case=") else {
        return LabelEvidence::Absent;
    };
    if behavior.trim().is_empty() || case.trim() != format!("{{{}}}\");", labels.binding) {
        return LabelEvidence::Absent;
    }
    LabelEvidence::BehaviorAndCases {
        behavior: BehaviorEvidence::new(behavior.trim()),
        cases: CaseEvidence(labels.values.clone()),
    }
}

// Only claim evidence for simple, complete literal tables. Never infer partial cases.
pub(super) fn parse_case_values(line: &str) -> Option<LoopLabels> {
    let (binding, values) = line
        .trim_start()
        .strip_prefix("for ")?
        .split_once(" in [")?;
    let values = values.trim_end().strip_suffix("] {")?.trim_end();
    let values = values
        .trim_end_matches(',')
        .split(',')
        .map(|value| {
            let label = value.trim().strip_prefix('"')?.strip_suffix('"')?;
            (!label.contains(['"', '\\'])).then(|| label.to_owned())
        })
        .collect::<Option<Vec<_>>>()?;
    Some(LoopLabels {
        binding: binding.to_owned(),
        values,
    })
}
