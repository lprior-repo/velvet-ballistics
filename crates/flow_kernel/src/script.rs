use std::collections::BTreeMap;

use crate::linear::{Formula, Linear, Sort, name};
use crate::reader::{SExpr, expect_list, read_all};
use crate::{Budget, Refusal};

const OPTIONS: [&str; 6] = [
    "(set-option :auto_config false)",
    "(set-option :smt.random_seed 0)",
    "(set-option :sat.random_seed 0)",
    "(set-option :parallel.enable false)",
    "(set-option :timeout 4294967295)",
    "(set-option :rlimit 20000000)",
];

#[derive(Debug)]
pub(crate) struct Script {
    pub(crate) declarations: Vec<(String, Sort)>,
    pub(crate) assertions: Vec<Formula>,
    pub(crate) ints: BTreeMap<String, usize>,
    pub(crate) bools: BTreeMap<String, usize>,
}

pub(crate) fn parse(text: &str, budget: &mut Budget) -> Result<Script, Refusal> {
    let forms = read_all(text.as_bytes(), 130, budget)?;
    if forms.len() < 8 {
        return Err(Refusal::Syntax);
    }
    for (form, expected) in forms.iter().zip(OPTIONS) {
        let items = form.list()?;
        let atoms = items
            .iter()
            .map(SExpr::atom)
            .collect::<Result<Vec<_>, _>>()?;
        let actual = atoms.join(" ");
        if actual != expected.trim_start_matches('(').trim_end_matches(')') {
            return Err(Refusal::Syntax);
        }
    }
    expect_list(forms.get(6).ok_or(Refusal::Syntax)?, "set-logic", 2)?;
    if !forms
        .get(6)
        .and_then(|form| form.list().ok())
        .and_then(|items| items.get(1))
        .is_some_and(|value| value.is_atom("QF_LIA"))
    {
        return Err(Refusal::Syntax);
    }
    if !forms
        .last()
        .is_some_and(|form| matches!(form.list(), Ok(items) if items.len() == 1 && items.first().is_some_and(|v| v.is_atom("check-sat"))))
    {
        return Err(Refusal::Syntax);
    }

    let mut script = Script {
        declarations: Vec::new(),
        assertions: Vec::new(),
        ints: BTreeMap::new(),
        bools: BTreeMap::new(),
    };
    let mut seen_assert = false;
    for form in forms
        .get(7..forms.len().saturating_sub(1))
        .ok_or(Refusal::Syntax)?
    {
        let items = form.list()?;
        match items.first().map(SExpr::atom).transpose()? {
            Some("declare-const") if items.len() == 3 && !seen_assert => {
                let symbol = items.get(1).ok_or(Refusal::Syntax)?.atom()?;
                name(symbol)?;
                let sort = match items.get(2).ok_or(Refusal::Syntax)?.atom()? {
                    "Int" => Sort::Int,
                    "Bool" => Sort::Bool,
                    _ => return Err(Refusal::Syntax),
                };
                if script.ints.contains_key(symbol) || script.bools.contains_key(symbol) {
                    return Err(Refusal::Duplicate);
                }
                match sort {
                    Sort::Int => {
                        let index = script.ints.len();
                        script.ints.insert(symbol.to_owned(), index);
                    }
                    Sort::Bool => {
                        let index = script.bools.len();
                        script.bools.insert(symbol.to_owned(), index);
                    }
                }
                script.declarations.push((symbol.to_owned(), sort));
            }
            Some("assert") if items.len() == 2 => {
                seen_assert = true;
                script.assertions.push(parse_formula(
                    items.get(1).ok_or(Refusal::Syntax)?,
                    &script,
                    0,
                    budget,
                )?);
            }
            _ => return Err(Refusal::Syntax),
        }
    }
    Ok(script)
}

fn parse_formula(
    value: &SExpr,
    script: &Script,
    depth: usize,
    budget: &mut Budget,
) -> Result<Formula, Refusal> {
    budget.tick()?;
    if depth >= 128 {
        return Err(Refusal::TooLarge);
    }
    let next_depth = depth.checked_add(1).ok_or(Refusal::TooLarge)?;
    if let Ok(text) = value.atom() {
        return match text {
            "true" => Ok(Formula::Constant(true)),
            "false" => Ok(Formula::Constant(false)),
            _ => script
                .bools
                .get(text)
                .copied()
                .map(Formula::Variable)
                .ok_or(Refusal::Undeclared),
        };
    }
    let items = value.list()?;
    let head = items.first().ok_or(Refusal::Syntax)?.atom()?;
    let args = items.get(1..).ok_or(Refusal::Syntax)?;
    match head {
        "not" if args.len() == 1 => Ok(Formula::Not(Box::new(parse_formula(
            args.first().ok_or(Refusal::Syntax)?,
            script,
            next_depth,
            budget,
        )?))),
        "and" | "or" if args.len() >= 2 => {
            let mut parsed = Vec::new();
            for arg in args {
                parsed.push(parse_formula(arg, script, next_depth, budget)?);
            }
            if head == "and" {
                Ok(Formula::And(parsed))
            } else {
                Ok(Formula::Or(parsed))
            }
        }
        "=>" if args.len() == 2 => Ok(Formula::Or(vec![
            Formula::Not(Box::new(parse_formula(
                args.first().ok_or(Refusal::Syntax)?,
                script,
                next_depth,
                budget,
            )?)),
            parse_formula(
                args.get(1).ok_or(Refusal::Syntax)?,
                script,
                next_depth,
                budget,
            )?,
        ])),
        "<=" | "<" | ">=" | ">" | "=" if args.len() == 2 => {
            let left = parse_term(args.first().ok_or(Refusal::Syntax)?, script, 0, budget)?;
            let right = parse_term(args.get(1).ok_or(Refusal::Syntax)?, script, 0, budget)?;
            let difference = left.sub(&right)?;
            match head {
                "<=" => Ok(Formula::Le(difference)),
                "<" => Ok(Formula::Le(difference.add(&Linear::constant(1))?)),
                ">=" => Ok(Formula::Le(right.sub(&left)?)),
                ">" => Ok(Formula::Le(right.sub(&left)?.add(&Linear::constant(1))?)),
                "=" => Ok(Formula::And(vec![
                    Formula::Le(difference.clone()),
                    Formula::Le(difference.neg()?),
                ])),
                _ => Err(Refusal::Syntax),
            }
        }
        _ => Err(Refusal::Syntax),
    }
}

pub(crate) fn parse_term(
    value: &SExpr,
    script: &Script,
    depth: usize,
    budget: &mut Budget,
) -> Result<Linear, Refusal> {
    budget.tick()?;
    if depth >= 128 {
        return Err(Refusal::TooLarge);
    }
    let next_depth = depth.checked_add(1).ok_or(Refusal::TooLarge)?;
    if let Ok(text) = value.atom() {
        if let Ok(number) = crate::linear::natural(text) {
            return Ok(Linear::constant(number));
        }
        return script
            .ints
            .get(text)
            .copied()
            .map(Linear::variable)
            .ok_or(Refusal::Undeclared);
    }
    let items = value.list()?;
    let head = items.first().ok_or(Refusal::Syntax)?.atom()?;
    let args = items.get(1..).ok_or(Refusal::Syntax)?;
    match head {
        "-" if args.len() == 1 => crate::linear::integer(value).map(Linear::constant),
        "+" if args.len() >= 2 => {
            let mut result = Linear::constant(0);
            for arg in args {
                result = result.add(&parse_term(arg, script, next_depth, budget)?)?;
            }
            Ok(result)
        }
        "-" if args.len() == 2 => parse_term(
            args.first().ok_or(Refusal::Syntax)?,
            script,
            next_depth,
            budget,
        )?
        .sub(&parse_term(
            args.get(1).ok_or(Refusal::Syntax)?,
            script,
            next_depth,
            budget,
        )?),
        "*" if args.len() == 2 => {
            let factor = crate::linear::integer(args.first().ok_or(Refusal::Syntax)?)?;
            parse_term(
                args.get(1).ok_or(Refusal::Syntax)?,
                script,
                next_depth,
                budget,
            )?
            .scale(factor)
        }
        _ => Err(Refusal::Syntax),
    }
}
