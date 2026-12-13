#![forbid(unsafe_code)]
use crate::{AuthorValue, CompileError};
use vb_core::{CompiledInputConstraint, InputSlotKind};

#[path = "input_schema_constraints.rs"]
mod constraints;
use constraints::constraint_from_entries;
#[path = "input_schema_defaults.rs"]
pub(super) mod defaults;
#[path = "input_schema_fields.rs"]
mod fields;

pub(super) fn kind_from_input_schema(value: &AuthorValue) -> Result<InputSlotKind, CompileError> {
    match value {
        AuthorValue::Text(s) => match s.as_str() {
            "text" => Ok(InputSlotKind::Symbol),
            "number" => Ok(InputSlotKind::I64),
            "boolean" => Ok(InputSlotKind::Bool),
            "object" => Ok(InputSlotKind::Object),
            "any" => Ok(InputSlotKind::Any),
            "list<any>" | "list<text>" | "list<number>" | "list<boolean>" => {
                Ok(InputSlotKind::List)
            }
            _ => Err(CompileError::InvalidInputSchema {
                field: "inputs",
                expected: "an allowed input schema",
            }),
        },
        AuthorValue::Mapping(entries) => {
            if entries.iter().filter(|e| e.key == "is").count() > 1 {
                return Err(CompileError::InvalidInputSchema {
                    field: "inputs",
                    expected: "a single is discriminator in an allowed input schema",
                });
            }
            let is_entry = entries.iter().find(|e| e.key == "is");
            match is_entry {
                Some(entry) => match &entry.value {
                    AuthorValue::Text(s) => match s.as_str() {
                        "text" => Ok(InputSlotKind::Symbol),
                        "number" => Ok(InputSlotKind::I64),
                        "boolean" => Ok(InputSlotKind::Bool),
                        "object" => Ok(InputSlotKind::Object),
                        "list" => Ok(InputSlotKind::List),
                        "any" => Ok(InputSlotKind::Any),
                        _ => Err(CompileError::InvalidInputSchema {
                            field: "inputs",
                            expected: "an allowed input schema",
                        }),
                    },
                    _ => Err(CompileError::InvalidInputSchema {
                        field: "inputs",
                        expected: "an allowed input schema",
                    }),
                },
                None => Err(CompileError::InvalidInputSchema {
                    field: "inputs",
                    expected: "an allowed input schema",
                }),
            }
        }
        _ => Err(CompileError::InvalidInputSchema {
            field: "inputs",
            expected: "an allowed input schema",
        }),
    }
}

pub(super) fn constraint_from_input_schema(
    value: &AuthorValue,
) -> Result<CompiledInputConstraint, CompileError> {
    fields::lower(value)
}

#[cfg(test)]
mod tests {
    use super::kind_from_input_schema;
    use crate::{AuthorEntry, AuthorValue, CompileError};

    #[test]
    fn kind_from_input_schema_rejects_repeated_is_discriminator() {
        let value = AuthorValue::Mapping(vec![
            AuthorEntry {
                key: "is".into(),
                value: AuthorValue::Text("text".into()),
            },
            AuthorEntry {
                key: "is".into(),
                value: AuthorValue::Text("number".into()),
            },
        ]);
        assert!(matches!(
            kind_from_input_schema(&value),
            Err(CompileError::InvalidInputSchema { .. })
        ));
    }
}
