//! Strict parsing and independent evaluation of Z3 sat models.

use super::CertError;
use super::linear::{Value, complete_eval};
use super::sexpr::{self, Node};
use crate::proof::lia::{Script, Sort};
use crate::proof::solver::Solver;
use std::collections::BTreeMap;
use std::time::Duration;

/// Ask the second, model-producing script and return a certificate in declaration order.
pub fn sat_model(
    solver: &Solver,
    script: &Script,
    watchdog: Duration,
) -> Result<String, CertError> {
    super::linear::check_sorts(script).map_err(|()| CertError::InvalidModel)?;
    let text = script.model_text()?;
    let output = crate::proof::solver::run(solver, &text, watchdog, false)?;
    if !output.status.success() || !output.stderr.is_empty() {
        return Err(CertError::InvalidModel);
    }
    let bytes = std::str::from_utf8(&output.stdout).map_err(|_| CertError::InvalidModel)?;
    let roots = sexpr::parse(bytes).map_err(|()| CertError::InvalidModel)?;
    let mut roots = roots.into_iter();
    let answer = roots.next().ok_or(CertError::InvalidModel)?;
    let values = roots.next().ok_or(CertError::InvalidModel)?;
    if roots.next().is_some() || answer.atom() != Ok("sat") {
        return Err(CertError::InvalidModel);
    }
    let entries = values.list().map_err(|_| CertError::InvalidModel)?;
    if entries.len() != script.declarations().len() {
        return Err(CertError::InvalidModel);
    }
    let mut values_by_name = BTreeMap::new();
    for (declaration, entry) in script.declarations().iter().zip(entries) {
        let fields = entry.list().map_err(|_| CertError::InvalidModel)?;
        if fields.len() != 2
            || fields.first().and_then(|node| node.atom().ok()) != Some(declaration.name.as_str())
        {
            return Err(CertError::InvalidModel);
        }
        let value = fields.get(1).ok_or(CertError::InvalidModel)?;
        let value = match declaration.sort {
            Sort::Int => Value::Int(parse_integer(value)?),
            Sort::Bool => Value::Bool(parse_bool(value)?),
        };
        if values_by_name
            .insert(declaration.name.clone(), value)
            .is_some()
        {
            return Err(CertError::InvalidModel);
        }
    }
    for assertion in script.assertions() {
        if !complete_eval(assertion, &values_by_name).map_err(|()| CertError::InvalidModel)? {
            return Err(CertError::ModelMismatch);
        }
    }
    let mut certificate = String::from("(model");
    for declaration in script.declarations() {
        let value = values_by_name
            .get(&declaration.name)
            .ok_or(CertError::InvalidModel)?;
        certificate.push(' ');
        certificate.push('(');
        certificate.push_str(&declaration.name);
        certificate.push(' ');
        match value {
            Value::Int(value) => print_integer(&mut certificate, *value),
            Value::Bool(value) => certificate.push_str(if *value { "true" } else { "false" }),
        }
        certificate.push(')');
    }
    certificate.push(')');
    Ok(certificate)
}

fn parse_bool(node: &Node) -> Result<bool, CertError> {
    match node.atom() {
        Ok("true") => Ok(true),
        Ok("false") => Ok(false),
        _ => Err(CertError::InvalidModel),
    }
}

fn parse_integer(node: &Node) -> Result<i128, CertError> {
    match node {
        Node::Atom(value) => parse_natural(value)
            .and_then(|value| i128::try_from(value).map_err(|_| CertError::InvalidModel)),
        Node::List(fields) => {
            if fields.len() != 2 || fields.first().and_then(|node| node.atom().ok()) != Some("-") {
                return Err(CertError::InvalidModel);
            }
            let magnitude = fields
                .get(1)
                .ok_or(CertError::InvalidModel)?
                .atom()
                .map_err(|()| CertError::InvalidModel)?;
            let magnitude = parse_natural(magnitude)?;
            if magnitude == i128::MIN.unsigned_abs() {
                Ok(i128::MIN)
            } else {
                i128::try_from(magnitude)
                    .map_err(|_| CertError::InvalidModel)?
                    .checked_neg()
                    .ok_or(CertError::InvalidModel)
            }
        }
    }
}

fn parse_natural(text: &str) -> Result<u128, CertError> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(CertError::InvalidModel);
    }
    text.parse::<u128>().map_err(|_| CertError::InvalidModel)
}

fn print_integer(output: &mut String, value: i128) {
    if value < 0 {
        // The sign is separated from the magnitude so MIN is not negated.
        let magnitude = value.unsigned_abs();
        output.push_str("(- ");
        output.push_str(&magnitude.to_string());
        output.push(')');
    } else {
        output.push_str(&value.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_negative_min_without_overflow() {
        let node = Node::List(vec![
            Node::Atom("-".to_owned()),
            Node::Atom("170141183460469231731687303715884105728".to_owned()),
        ]);
        assert_eq!(parse_integer(&node), Ok(i128::MIN));
    }

    #[test]
    fn integer_parser_rejects_overflow_and_non_numerals() {
        let node = Node::List(vec![
            Node::Atom("-".to_owned()),
            Node::Atom("170141183460469231731687303715884105729".to_owned()),
        ]);
        assert_eq!(parse_integer(&node), Err(CertError::InvalidModel));
        assert_eq!(
            parse_integer(&Node::Atom("-1".to_owned())),
            Err(CertError::InvalidModel)
        );
    }

    #[test]
    fn integer_parser_accepts_smt_negative() {
        let node = Node::List(vec![
            Node::Atom("-".to_owned()),
            Node::Atom("12".to_owned()),
        ]);
        assert_eq!(parse_integer(&node), Ok(-12));
    }
}
