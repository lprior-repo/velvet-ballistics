#![forbid(unsafe_code)]
use crate::{CompileError, CompileErrors};
use saphyr::Yaml;

#[path = "schema_fields.rs"]
mod fields;

const MAX_SCHEMA_DEPTH: u16 = 64;

pub(crate) fn validate_input_schemas(doc: &Yaml<'_>) -> Result<(), CompileErrors> {
    let Some(node) = doc.as_mapping_get("inputs") else {
        return Ok(());
    };
    let Some(mapping) = node.as_mapping() else {
        return Err(CompileErrors(vec![CompileError::FieldShape {
            field: "inputs",
            expected: "a mapping",
        }]));
    };
    let mut errors = Vec::new();
    for (_, schema) in mapping {
        errors.append(&mut validate_input_schema(schema, SchemaScope::Input, 0));
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(CompileErrors(errors))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SchemaScope {
    Input,
    ObjectField,
}

impl SchemaScope {
    const fn allows_from(self) -> bool {
        matches!(self, Self::Input)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SchemaKind {
    Text,
    Number,
    Boolean,
    Object,
    List,
    Any,
}

impl SchemaKind {
    fn from_long_form(value: &str) -> Option<Self> {
        match value {
            "text" => Some(Self::Text),
            "number" => Some(Self::Number),
            "boolean" => Some(Self::Boolean),
            "object" => Some(Self::Object),
            "list" => Some(Self::List),
            "any" => Some(Self::Any),
            _ => None,
        }
    }

    fn from_list_element(value: &str) -> Option<Self> {
        match value {
            "any" => Some(Self::Any),
            "text" => Some(Self::Text),
            "number" => Some(Self::Number),
            "boolean" => Some(Self::Boolean),
            "object" => Some(Self::Object),
            _ => None,
        }
    }
}

fn validate_input_schema(schema: &Yaml<'_>, scope: SchemaScope, depth: u16) -> Vec<CompileError> {
    if depth > MAX_SCHEMA_DEPTH {
        return vec![CompileError::DepthLimit {
            depth,
            limit: MAX_SCHEMA_DEPTH,
        }];
    }
    if let Some(value) = schema.as_str() {
        validate_schema_shorthand(value)
    } else if let Some(mapping) = schema.as_mapping() {
        validate_schema_mapping(mapping, scope, depth)
    } else {
        vec![CompileError::FieldShape {
            field: "inputs",
            expected: "a mapping of input names to schema strings or schema mappings",
        }]
    }
}

fn validate_schema_shorthand(value: &str) -> Vec<CompileError> {
    if is_schema_shorthand(value) {
        Vec::new()
    } else {
        vec![CompileError::InvalidInputSchema {
            field: "inputs",
            expected: "an allowed schema shorthand",
        }]
    }
}

fn is_schema_shorthand(value: &str) -> bool {
    matches!(
        value,
        "text"
            | "number"
            | "boolean"
            | "object"
            | "any"
            | "list<any>"
            | "list<text>"
            | "list<number>"
            | "list<boolean>"
    )
}

mod helpers;
mod mapping;

use helpers::{invalid_schema, mapping_get, schema_bool, yaml_bool};
use mapping::validate_schema_mapping;

#[cfg(test)]
#[path = "schema/tests.rs"]
mod tests;
