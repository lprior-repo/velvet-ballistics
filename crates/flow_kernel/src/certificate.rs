use crate::linear::{Formula, Linear, integer, natural};
use crate::reader::{SExpr, expect_list, read};
use crate::script::{Script, parse_term};
use crate::{Budget, Refusal};

pub(crate) fn check_sat(
    script: &Script,
    certificate: &str,
    budget: &mut Budget,
) -> Result<(), Refusal> {
    let root = read(certificate.as_bytes(), 130, budget)?;
    let entries = expect_list(&root, "model", root.list()?.len())?;
    if entries.len() != script.declarations.len() {
        return Err(Refusal::InvalidCertificate);
    }
    let mut ints = vec![0i128; script.ints.len()];
    let mut bools = vec![false; script.bools.len()];
    for (entry, (expected_name, sort)) in entries.iter().zip(&script.declarations) {
        let pair = entry.list()?;
        if pair.len() != 2 || pair.first().ok_or(Refusal::Syntax)?.atom()? != expected_name {
            return Err(Refusal::InvalidCertificate);
        }
        let value = pair.get(1).ok_or(Refusal::Syntax)?;
        match sort {
            crate::linear::Sort::Int => {
                let index = script.ints.get(expected_name).ok_or(Refusal::Undeclared)?;
                let slot = ints.get_mut(*index).ok_or(Refusal::Undeclared)?;
                *slot = integer(value)?;
            }
            crate::linear::Sort::Bool => {
                let index = script.bools.get(expected_name).ok_or(Refusal::Undeclared)?;
                let slot = bools.get_mut(*index).ok_or(Refusal::Undeclared)?;
                *slot = match value.atom()? {
                    "true" => true,
                    "false" => false,
                    _ => return Err(Refusal::Syntax),
                };
            }
        }
    }
    for assertion in &script.assertions {
        if !assertion.evaluate(&bools, &ints, budget)? {
            return Err(Refusal::InvalidCertificate);
        }
    }
    Ok(())
}

#[derive(Clone)]
enum Assumption {
    Bool(usize, bool),
    Le(Linear),
}

enum Visit<'a> {
    Node(&'a SExpr, usize),
    Push(Assumption),
    Pop,
}

pub(crate) fn check_unsat(
    script: &Script,
    certificate: &str,
    budget: &mut Budget,
) -> Result<(), Refusal> {
    let root = read(certificate.as_bytes(), 4_100, budget)?;
    let mut path = Vec::new();
    let mut work = vec![Visit::Node(&root, 0)];
    while let Some(visit) = work.pop() {
        budget.tick()?;
        match visit {
            Visit::Pop => {
                path.pop();
            }
            Visit::Push(assumption) => path.push(assumption),
            Visit::Node(node, depth) => {
                if depth > 4_096 {
                    return Err(Refusal::TooLarge);
                }
                let child_depth = depth.checked_add(1).ok_or(Refusal::TooLarge)?;
                let items = node.list()?;
                let head = items.first().ok_or(Refusal::Syntax)?.atom()?;
                match head {
                    "leaf" => check_leaf(
                        script,
                        &items.get(1..).ok_or(Refusal::Syntax)?,
                        &path,
                        budget,
                    )?,
                    "bool" if items.len() == 4 => {
                        let symbol = items.get(1).ok_or(Refusal::Syntax)?.atom()?;
                        let index = script
                            .bools
                            .get(symbol)
                            .copied()
                            .ok_or(Refusal::Undeclared)?;
                        work.push(Visit::Pop);
                        work.push(Visit::Node(
                            items.get(3).ok_or(Refusal::Syntax)?,
                            child_depth,
                        ));
                        work.push(Visit::Push(Assumption::Bool(index, false)));
                        work.push(Visit::Pop);
                        work.push(Visit::Node(
                            items.get(2).ok_or(Refusal::Syntax)?,
                            child_depth,
                        ));
                        work.push(Visit::Push(Assumption::Bool(index, true)));
                    }
                    "le" if items.len() == 5 => {
                        let term =
                            parse_term(items.get(1).ok_or(Refusal::Syntax)?, script, 0, budget)?;
                        let bound = integer(items.get(2).ok_or(Refusal::Syntax)?)?;
                        let left_linear = term.sub(&Linear::constant(bound))?;
                        let right_linear = Linear::constant(bound)
                            .add(&Linear::constant(1))?
                            .sub(&term)?;
                        work.push(Visit::Pop);
                        work.push(Visit::Node(
                            items.get(4).ok_or(Refusal::Syntax)?,
                            child_depth,
                        ));
                        work.push(Visit::Push(Assumption::Le(right_linear)));
                        work.push(Visit::Pop);
                        work.push(Visit::Node(
                            items.get(3).ok_or(Refusal::Syntax)?,
                            child_depth,
                        ));
                        work.push(Visit::Push(Assumption::Le(left_linear)));
                    }
                    _ => return Err(Refusal::Syntax),
                }
            }
        }
    }
    Ok(())
}

fn check_leaf(
    script: &Script,
    refs: &[SExpr],
    path: &[Assumption],
    budget: &mut Budget,
) -> Result<(), Refusal> {
    match leaf_sum(script, refs, path, budget, false) {
        Ok(sum) if sum.terms.is_empty() && sum.constant >= 1 => return Ok(()),
        Ok(_) | Err(Refusal::InvalidCertificate) => {}
        Err(error) => return Err(error),
    }
    let sum = leaf_sum(script, refs, path, budget, true)?;
    if !sum.terms.is_empty() || sum.constant < 1 {
        return Err(Refusal::InvalidCertificate);
    }
    Ok(())
}

fn leaf_sum(
    script: &Script,
    refs: &[SExpr],
    path: &[Assumption],
    budget: &mut Budget,
    simplify_references: bool,
) -> Result<Linear, Refusal> {
    let mut sum = Linear::constant(0);
    for reference in refs {
        budget.tick()?;
        let pair = reference.list()?;
        if pair.len() != 2 {
            return Err(Refusal::Syntax);
        }
        let weight = natural(pair.get(1).ok_or(Refusal::Syntax)?.atom()?)?;
        let linear = referenced_linear(
            script,
            pair.first().ok_or(Refusal::Syntax)?,
            path,
            budget,
            simplify_references,
        )?;
        sum = sum.add(&linear.scale(weight)?)?;
    }
    Ok(sum)
}

fn referenced_linear(
    script: &Script,
    reference: &SExpr,
    path: &[Assumption],
    budget: &mut Budget,
    simplify_references: bool,
) -> Result<Linear, Refusal> {
    let text = reference.atom()?;
    let (kind, numbers) = text
        .split_once('.')
        .map_or((text, None), |(left, right)| (left, Some(right)));
    let formula = if let Some(rest) = kind.strip_prefix('p') {
        if numbers.is_some() {
            return Err(Refusal::Syntax);
        }
        let index = parse_index(rest)?;
        return match path.get(index).ok_or(Refusal::InvalidCertificate)? {
            Assumption::Le(linear) => Ok(linear.clone()),
            Assumption::Bool(_, _) => Err(Refusal::InvalidCertificate),
        };
    } else if let Some(rest) = kind.strip_prefix('a') {
        let index = parse_index(rest)?;
        let original = script
            .assertions
            .get(index)
            .ok_or(Refusal::InvalidCertificate)?;
        if !simplify_references {
            if numbers.is_some() {
                return Err(Refusal::InvalidCertificate);
            }
            return match original {
                Formula::Constant(value) => Ok(Linear::constant(if *value { 0 } else { 1 })),
                Formula::Le(linear) => Ok(linear.clone()),
                Formula::Variable(variable) => {
                    let mut assumed = None;
                    for assumption in path {
                        budget.tick()?;
                        if let Assumption::Bool(other, value) = assumption {
                            if other == variable {
                                assumed = Some(*value);
                            }
                        }
                    }
                    match assumed {
                        Some(true) => Ok(Linear::constant(0)),
                        Some(false) => Ok(Linear::constant(1)),
                        None => Err(Refusal::InvalidCertificate),
                    }
                }
                _ => Err(Refusal::InvalidCertificate),
            };
        }
        let simplified = simplify(original, path, budget)?;
        if let Some(conjunct) = numbers {
            let conjunct = parse_index(conjunct)?;
            match simplified {
                Formula::And(items) => items
                    .get(conjunct)
                    .cloned()
                    .ok_or(Refusal::InvalidCertificate)?,
                _ => return Err(Refusal::InvalidCertificate),
            }
        } else {
            simplified
        }
    } else {
        return Err(Refusal::Syntax);
    };
    match formula {
        Formula::Constant(true) => Ok(Linear::constant(0)),
        Formula::Constant(false) => Ok(Linear::constant(1)),
        Formula::Le(linear) => {
            for assumption in path {
                budget.tick()?;
                if let Assumption::Le(other) = assumption {
                    if &linear == other {
                        return Ok(Linear::constant(0));
                    }
                    if linear == Linear::constant(1).sub(other)? {
                        return Ok(Linear::constant(1));
                    }
                }
            }
            Ok(linear)
        }
        Formula::Variable(index) => {
            let mut assumed = None;
            for assumption in path {
                budget.tick()?;
                if let Assumption::Bool(other, value) = assumption {
                    if *other == index {
                        assumed = Some(*value);
                    }
                }
            }
            match assumed {
                Some(true) => Ok(Linear::constant(0)),
                Some(false) => Ok(Linear::constant(1)),
                None => Err(Refusal::InvalidCertificate),
            }
        }
        _ => Err(Refusal::InvalidCertificate),
    }
}

fn parse_index(text: &str) -> Result<usize, Refusal> {
    if text.is_empty()
        || (text.len() > 1 && text.starts_with('0'))
        || !text.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(Refusal::Syntax);
    }
    text.parse::<usize>().map_err(|_| Refusal::TooLarge)
}

fn simplify(
    formula: &Formula,
    path: &[Assumption],
    budget: &mut Budget,
) -> Result<Formula, Refusal> {
    enum Step<'a> {
        Visit(&'a Formula, bool),
        Join(usize, bool),
    }
    let mut work = vec![Step::Visit(formula, false)];
    let mut values = Vec::new();
    while let Some(step) = work.pop() {
        budget.tick()?;
        match step {
            Step::Join(count, and) => {
                let split = values.len().checked_sub(count).ok_or(Refusal::TooLarge)?;
                let children = values.split_off(split);
                let mut kept = Vec::new();
                let mut decided = false;
                for child in children {
                    match child {
                        Formula::Constant(value) if value == and => {}
                        Formula::Constant(_) => {
                            values.push(Formula::Constant(!and));
                            decided = true;
                            break;
                        }
                        Formula::And(grandchildren) if and => kept.extend(grandchildren),
                        Formula::Or(grandchildren) if !and => kept.extend(grandchildren),
                        other => kept.push(other),
                    }
                }
                if decided {
                    continue;
                }
                match kept.len() {
                    0 => values.push(Formula::Constant(and)),
                    1 => values.push(kept.pop().ok_or(Refusal::InvalidCertificate)?),
                    _ if and => values.push(Formula::And(kept)),
                    _ => values.push(Formula::Or(kept)),
                }
            }
            Step::Visit(current, negated) => {
                let next = match current {
                    Formula::Constant(value) => {
                        Formula::Constant(if negated { !value } else { *value })
                    }
                    Formula::Le(linear) => {
                        let linear = if negated {
                            Linear::constant(1).sub(linear)?
                        } else {
                            linear.clone()
                        };
                        if linear.terms.is_empty() {
                            values.push(Formula::Constant(linear.constant <= 0));
                            continue;
                        }
                        let mut equal = false;
                        let mut opposite = false;
                        for assumption in path {
                            budget.tick()?;
                            if let Assumption::Le(other) = assumption {
                                equal |= linear == *other;
                                opposite |= linear == Linear::constant(1).sub(other)?;
                            }
                        }
                        if equal || opposite {
                            Formula::Constant(equal)
                        } else {
                            Formula::Le(linear)
                        }
                    }
                    Formula::Variable(index) => {
                        let mut value = None;
                        for assumption in path {
                            budget.tick()?;
                            if let Assumption::Bool(other, assumed) = assumption {
                                if other == index {
                                    if value.is_some_and(|old| old != *assumed) {
                                        return Err(Refusal::InvalidCertificate);
                                    }
                                    value = Some(*assumed);
                                }
                            }
                        }
                        match value {
                            Some(value) => Formula::Constant(if negated { !value } else { value }),
                            None => {
                                let variable = Formula::Variable(*index);
                                if negated {
                                    Formula::Not(Box::new(variable))
                                } else {
                                    variable
                                }
                            }
                        }
                    }
                    Formula::Not(inner) => {
                        work.push(Step::Visit(inner, !negated));
                        continue;
                    }
                    Formula::And(items) | Formula::Or(items) => {
                        let and = matches!(current, Formula::And(_)) != negated;
                        work.push(Step::Join(items.len(), and));
                        for item in items.iter().rev() {
                            work.push(Step::Visit(item, negated));
                        }
                        continue;
                    }
                };
                values.push(next);
            }
        }
        if work.len().saturating_add(values.len()) > 65_536 {
            return Err(Refusal::TooLarge);
        }
    }
    if values.len() != 1 {
        return Err(Refusal::InvalidCertificate);
    }
    values.pop().ok_or(Refusal::InvalidCertificate)
}
