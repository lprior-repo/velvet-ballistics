use super::expr::value_fact;
use crate::CompileError;
use crate::ast::{AstMapEntry, AstValue, WorkflowAst};
use std::collections::HashMap;
use vb_validate::type_taint::Taint;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ValueType {
    Null,
    Boolean,
    Number,
    Text,
    Object,
    List,
    Any,
}

impl ValueType {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Boolean => "boolean",
            Self::Number => "number",
            Self::Text => "text",
            Self::Object => "object",
            Self::List => "list",
            Self::Any => "any",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ValueFact {
    pub(super) value_type: ValueType,
    pub(super) taint: Taint,
}

impl ValueFact {
    pub(super) const fn clean(value_type: ValueType) -> Self {
        Self {
            value_type,
            taint: Taint::Clean,
        }
    }

    pub(super) const fn merge(self, other: Self) -> Self {
        let taint = match (self.taint, other.taint) {
            (Taint::Secret, _) | (_, Taint::Secret) => Taint::Secret,
            (Taint::DerivedFromSecret, _) | (_, Taint::DerivedFromSecret) => {
                Taint::DerivedFromSecret
            }
            (Taint::Clean, Taint::Clean) => Taint::Clean,
            // SAFETY: Taint is marked #[non_exhaustive]. This arm handles any
            // future variants conservatively as Secret (most restrictive).
            #[allow(unreachable_code)]
            (_, _) => Taint::Secret,
        };
        Self {
            value_type: self.value_type,
            taint,
        }
    }
}

pub(super) struct Facts<'a> {
    pub(super) inputs: HashMap<&'a str, ValueFact>,
    pub(super) vars: HashMap<&'a str, ValueFact>,
    pub(super) secrets: HashMap<&'a str, ValueFact>,
    pub(super) step_slots: HashMap<&'a str, usize>,
    pub(super) slots: Vec<Option<ValueFact>>,
}

impl<'a> Facts<'a> {
    pub(super) fn new(ast: &'a WorkflowAst) -> Self {
        let mut step_slots = HashMap::with_capacity(ast.steps.len());
        for (index, step) in ast.steps.iter().enumerate() {
            step_slots.insert(step.id.as_ref(), index);
        }
        let mut facts = Self {
            inputs: input_facts(&ast.inputs),
            vars: HashMap::with_capacity(ast.vars.len()),
            secrets: secret_facts(&ast.secrets),
            step_slots,
            slots: vec![None; ast.steps.len()],
        };
        for entry in &ast.vars {
            let fact = value_fact(&entry.value, Some(&facts));
            facts.vars.insert(entry.name.as_ref(), fact);
        }
        facts
    }

    pub(super) fn write_slot(&mut self, index: usize, fact: ValueFact) {
        if let Some(slot) = self.slots.get_mut(index) {
            *slot = Some(fact);
        }
    }

    pub(super) fn read_slot(
        &self,
        index: usize,
        field: &'static str,
    ) -> Result<ValueFact, CompileError> {
        match self.slots.get(index).and_then(|slot| *slot) {
            Some(fact) => Ok(fact),
            None => Err(CompileError::UnknownSlotType { field, slot: index }),
        }
    }
}

pub(super) fn input_facts(entries: &[AstMapEntry<AstValue>]) -> HashMap<&str, ValueFact> {
    let mut facts = HashMap::with_capacity(entries.len());
    for entry in entries {
        match facts.entry(entry.name.as_ref()) {
            std::collections::hash_map::Entry::Occupied(mut fact) => {
                fact.insert(input_schema_fact(&entry.value));
            }
            std::collections::hash_map::Entry::Vacant(fact) => {
                fact.insert(input_schema_fact(&entry.value));
            }
        }
    }
    facts
}

pub(super) fn input_schema_fact(value: &AstValue) -> ValueFact {
    match value {
        AstValue::Text(name) => ValueFact::clean(schema_type(name)),
        AstValue::Mapping(entries) => schema_mapping_fact(entries),
        _ => ValueFact::clean(ValueType::Any),
    }
}

pub(super) fn schema_mapping_fact(entries: &[AstMapEntry<AstValue>]) -> ValueFact {
    let mut value_type = ValueType::Any;
    let mut taint = Taint::Clean;
    for entry in entries {
        match (entry.name.as_ref(), &entry.value) {
            ("is", AstValue::Text(name)) => value_type = schema_type(name),
            ("secret", AstValue::Bool(true)) => taint = Taint::Secret,
            _ => {}
        }
    }
    ValueFact { value_type, taint }
}

pub(super) fn schema_type(name: &str) -> ValueType {
    match name {
        "text" => ValueType::Text,
        "number" => ValueType::Number,
        "boolean" => ValueType::Boolean,
        "object" => ValueType::Object,
        "list" | "list<any>" | "list<text>" | "list<number>" | "list<boolean>" => ValueType::List,
        _ => ValueType::Any,
    }
}

pub(super) fn secret_facts<T>(entries: &[AstMapEntry<T>]) -> HashMap<&str, ValueFact> {
    let mut facts = HashMap::with_capacity(entries.len());
    for entry in entries {
        match facts.entry(entry.name.as_ref()) {
            std::collections::hash_map::Entry::Occupied(mut fact) => {
                fact.insert(ValueFact {
                    value_type: ValueType::Any,
                    taint: Taint::Secret,
                });
            }
            std::collections::hash_map::Entry::Vacant(fact) => {
                fact.insert(ValueFact {
                    value_type: ValueType::Any,
                    taint: Taint::Secret,
                });
            }
        }
    }
    facts
}
