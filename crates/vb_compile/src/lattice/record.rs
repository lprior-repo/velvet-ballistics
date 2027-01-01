use super::{Constraint, MAX_FIELDS, Value};

pub struct Field<'a> {
    pub name: &'a str,
    pub domain: Constraint,
    pub required: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Violation {
    pub field: String,
    pub code: &'static str,
}

pub(super) fn fault(name: &str, code: &'static str) -> Violation {
    let safe = name
        .bytes()
        .take(65)
        .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b));
    let field = if safe && name.len() <= 64 {
        name
    } else {
        "invalid_key"
    };
    Violation {
        field: field.into(),
        code,
    }
}

/// Match an entire closed record, retaining duplicate keys until validation.
///
/// # Errors
/// Returns the rejected field name and code, never its value.
pub fn check_record(schema: &[Field<'_>], values: &[(&str, Value<'_>)]) -> Result<(), Violation> {
    if schema.len() > MAX_FIELDS || values.len() > MAX_FIELDS {
        return Err(fault("record", "E_BUDGET"));
    }
    for field in schema {
        if field.name.is_empty()
            || field.name.len() > 64
            || schema.iter().filter(|f| f.name == field.name).count() != 1
        {
            return Err(fault(field.name, "E_SCHEMA"));
        }
    }
    validate_values(schema, values)
}
fn validate_values(schema: &[Field<'_>], values: &[(&str, Value<'_>)]) -> Result<(), Violation> {
    for (name, value) in values {
        let rule = schema
            .iter()
            .find(|f| f.name == *name)
            .ok_or_else(|| fault(name, "E_UNKNOWN"))?;
        if values.iter().filter(|(n, _)| n == name).count() != 1 {
            return Err(fault(name, "E_DUPLICATE"));
        }
        if !rule.domain.admits(*value) {
            return Err(fault(name, "E_BOTTOM"));
        }
    }
    for field in schema {
        if field.required && !values.iter().any(|(n, _)| *n == field.name) {
            return Err(fault(field.name, "E_REQUIRED"));
        }
    }
    Ok(())
}
