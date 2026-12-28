use super::super::{Facts, ValueFact, ValueType};
use super::MAX_TYPE_TAINT_DEPTH;
use crate::ast::{AstMapEntry, AstValue};
pub(in crate::type_taint) fn value_fact(value: &AstValue, facts: Option<&Facts<'_>>) -> ValueFact {
    value_fact_depth(value, facts, 0)
}

fn value_fact_depth(value: &AstValue, facts: Option<&Facts<'_>>, depth: usize) -> ValueFact {
    if depth > MAX_TYPE_TAINT_DEPTH {
        return ValueFact::secret(ValueType::Any);
    }
    let next_depth = depth.saturating_add(1);
    match value {
        AstValue::Null => ValueFact::clean(ValueType::Null),
        AstValue::Bool(_) => ValueFact::clean(ValueType::Boolean),
        AstValue::I64(_) => ValueFact::clean(ValueType::Number),
        AstValue::Text(_) => ValueFact::clean(ValueType::Text),
        AstValue::Reference(reference) => reference_fact(reference, facts),
        AstValue::Sequence(values) => sequence_fact(values, facts, next_depth),
        AstValue::Mapping(entries) => optional_object_fact_depth(entries, facts, next_depth),
    }
}

fn sequence_fact(values: &[AstValue], facts: Option<&Facts<'_>>, depth: usize) -> ValueFact {
    let mut fact = ValueFact::clean(ValueType::List);
    for value in values {
        fact = fact.merge(value_fact_depth(value, facts, depth));
    }
    fact
}

pub(in crate::type_taint) fn optional_object_fact(
    entries: &[AstMapEntry<AstValue>],
    facts: Option<&Facts<'_>>,
) -> ValueFact {
    optional_object_fact_depth(entries, facts, 0)
}

fn optional_object_fact_depth(
    entries: &[AstMapEntry<AstValue>],
    facts: Option<&Facts<'_>>,
    depth: usize,
) -> ValueFact {
    let mut fact = ValueFact::clean(ValueType::Object);
    for entry in entries {
        fact = fact.merge(value_fact_depth(&entry.value, facts, depth));
    }
    fact
}

pub(super) fn reference_fact(reference: &str, facts: Option<&Facts<'_>>) -> ValueFact {
    let Some(facts) = facts else {
        return ValueFact::secret(ValueType::Any);
    };
    let Some(body) = reference.strip_prefix('$') else {
        return ValueFact::clean(ValueType::Text);
    };
    let Some((root, tail)) = body.split_once('.') else {
        // An unresolved reference is not known to be public, so it must not be treated as clean.
        return ValueFact::secret(ValueType::Any);
    };
    let (name, sub_path) = match tail.split_once('.') {
        Some((name, rest)) => (name, Some(rest)),
        None => (tail, None),
    };
    let fact = match root {
        "input" | "inputs" => facts.inputs.get(name).copied(),
        "var" | "vars" => facts.vars.get(name).copied(),
        "secret" | "secrets" => facts.secrets.get(name).copied(),
        "slot" | "slots" => parse_ascii_usize(name)
            .and_then(|idx| facts.slots.get(idx))
            .and_then(|slot| *slot),
        "step" | "steps" => facts
            .step_slots
            .get(name)
            .and_then(|idx| facts.slots.get(*idx))
            .and_then(|slot| *slot),
        _ => None,
    };
    match fact {
        Some(fact) if sub_path.is_some() => ValueFact {
            value_type: ValueType::Any,
            taint: fact.taint,
        },
        Some(fact) => fact,
        // An unresolved root is not known to be public, so it must not be treated as clean.
        None => ValueFact::secret(ValueType::Any),
    }
}

fn parse_ascii_usize(text: &str) -> Option<usize> {
    if !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()) {
        text.parse::<usize>().ok()
    } else {
        None
    }
}
