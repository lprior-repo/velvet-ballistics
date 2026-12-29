use saphyr::Yaml;

/// True when a `finish` step appears anywhere under `steps`, at any nesting depth. Bodies are
/// reached through `steps` and through the `steps` of each entry of `branches`.
pub(super) fn steps_have_finish(steps: &[Yaml<'_>]) -> bool {
    let mut pending: Vec<&[Yaml<'_>]> = vec![steps];
    while let Some(list) = pending.pop() {
        for step in list {
            if step.as_mapping_get("finish").is_some() {
                return true;
            }
            pending.extend(nested_step_lists(step));
        }
    }
    false
}

fn nested_step_lists<'a>(step: &'a Yaml<'a>) -> Vec<&'a [Yaml<'a>]> {
    let mut lists = Vec::new();
    let Some(mapping) = step.as_mapping() else {
        return lists;
    };
    for (_, body) in mapping {
        if let Some(steps) = body.as_mapping_get("steps").and_then(|s| s.as_sequence()) {
            lists.push(steps.as_slice());
        }
        let branches = body
            .as_mapping_get("branches")
            .and_then(|b| b.as_sequence());
        for branch in branches.into_iter().flatten() {
            if let Some(steps) = branch.as_mapping_get("steps").and_then(|s| s.as_sequence()) {
                lists.push(steps.as_slice());
            }
        }
    }
    lists
}
