//! Deterministic branch-and-bound certificates for unsatisfiable QF_LIA scripts.
//!
//! A comparison node assigns one normalized script atom. An integer node adds
//! `x <= k` or `x >= k + 1`. Leaf references index the active inequalities in
//! atom order, followed by integer splits and then a possible false assertion.

use super::CertError;
use super::linear::{Linear, Value, complete_eval, script_atoms, simplify};
use super::rational::Rational;
use crate::proof::lia::{Formula, Script, Sort};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

const DEFAULT_FUEL: usize = 100_000;
const MAX_CERTIFICATE_BYTES: usize = 4_000_000;
const MAX_DEPTH: usize = 1_024;

#[derive(Clone, Debug)]
struct Inequality {
    linear: Linear,
    weights: BTreeMap<usize, i128>,
}

#[derive(Clone, Debug)]
struct Context {
    inequalities: Vec<Inequality>,
    false_reference: Option<usize>,
    complete: bool,
}

#[derive(Clone, Debug)]
enum Node {
    Leaf(Vec<(usize, i128)>),
    Bool {
        name: String,
        positive: Box<Node>,
        negative: Box<Node>,
    },
    Le {
        atom: usize,
        positive: Box<Node>,
        negative: Box<Node>,
    },
    Integer {
        name: String,
        bound: i128,
        low: Box<Node>,
        high: Box<Node>,
    },
}

#[derive(Clone, Debug)]
struct State {
    booleans: BTreeMap<String, bool>,
    comparisons: BTreeMap<Linear, bool>,
    integer_facts: Vec<Linear>,
}

impl State {
    fn root() -> Self {
        Self {
            booleans: BTreeMap::new(),
            comparisons: BTreeMap::new(),
            integer_facts: Vec::new(),
        }
    }
}

/// Construct and render an unsatisfiability certificate.
pub fn unsat_tree(script: &Script) -> Result<String, CertError> {
    unsat_tree_with_fuel(script, DEFAULT_FUEL)
}

fn unsat_tree_with_fuel(script: &Script, fuel: usize) -> Result<String, CertError> {
    super::linear::check_sorts(script).map_err(|()| CertError::Arithmetic)?;
    let atoms = script_atoms(script).map_err(|()| CertError::Arithmetic)?;
    let booleans = boolean_names(script);
    let mut budget = Budget { remaining: fuel };
    let node = search(script, &atoms, &booleans, State::root(), &mut budget, 0)?;
    let certificate = render(&node)?;
    if certificate.len() > MAX_CERTIFICATE_BYTES {
        return Err(CertError::TooLarge);
    }
    Ok(certificate)
}

struct Budget {
    remaining: usize,
}

impl Budget {
    fn spend(&mut self) -> Result<(), CertError> {
        self.remaining = self.remaining.checked_sub(1).ok_or(CertError::Fuel)?;
        Ok(())
    }
}

fn search(
    script: &Script,
    atoms: &[Linear],
    booleans: &[String],
    state: State,
    budget: &mut Budget,
    depth: usize,
) -> Result<Node, CertError> {
    budget.spend()?;
    if depth > MAX_DEPTH {
        return Err(CertError::Fuel);
    }
    let context = context(script, atoms, &state)?;
    if let Some(reference) = context.false_reference {
        return Ok(Node::Leaf(vec![(reference, 1)]));
    }
    if let Some(weights) = contradiction(&context.inequalities)? {
        return Ok(Node::Leaf(weights));
    }
    let next_depth = depth.checked_add(1).ok_or(CertError::Fuel)?;

    if let Some(name) = booleans
        .iter()
        .find(|name| !state.booleans.contains_key(*name))
        .cloned()
    {
        let mut positive_state = state.clone();
        positive_state.booleans.insert(name.clone(), true);
        let mut negative_state = state.clone();
        negative_state.booleans.insert(name.clone(), false);
        return Ok(Node::Bool {
            name,
            positive: Box::new(search(
                script,
                atoms,
                booleans,
                positive_state,
                budget,
                next_depth,
            )?),
            negative: Box::new(search(
                script,
                atoms,
                booleans,
                negative_state,
                budget,
                next_depth,
            )?),
        });
    }

    if let Some((index, atom)) = atoms
        .iter()
        .enumerate()
        .find(|(_, atom)| !state.comparisons.contains_key(*atom))
    {
        let mut positive_state = state.clone();
        positive_state.comparisons.insert(atom.clone(), true);
        let mut negative_state = state.clone();
        negative_state.comparisons.insert(atom.clone(), false);
        return Ok(Node::Le {
            atom: index,
            positive: Box::new(search(
                script,
                atoms,
                booleans,
                positive_state,
                budget,
                next_depth,
            )?),
            negative: Box::new(search(
                script,
                atoms,
                booleans,
                negative_state,
                budget,
                next_depth,
            )?),
        });
    }

    if !context.complete {
        return Err(CertError::NotUnsat);
    }
    if !finite_bounds(script, &context.inequalities)? {
        return Err(CertError::Unbounded);
    }
    let variables = variables(&context.inequalities);
    let Some(model) = rational_model(&context.inequalities, &variables)? else {
        return Err(CertError::Arithmetic);
    };
    if let Some((name, value)) = model.iter().find(|(_, value)| value.denominator() != 1) {
        let bound = value.floor()?;
        let mut low_state = state.clone();
        low_state
            .integer_facts
            .push(integer_bound(name, bound, true)?);
        let mut high_state = state;
        high_state
            .integer_facts
            .push(integer_bound(name, bound, false)?);
        return Ok(Node::Integer {
            name: name.clone(),
            bound,
            low: Box::new(search(
                script, atoms, booleans, low_state, budget, next_depth,
            )?),
            high: Box::new(search(
                script, atoms, booleans, high_state, budget, next_depth,
            )?),
        });
    }

    let values = integer_values(script, &state, &model)?;
    for assertion in script.assertions() {
        if !complete_eval(assertion, &values).map_err(|()| CertError::Arithmetic)? {
            return Err(CertError::Arithmetic);
        }
    }
    Err(CertError::NotUnsat)
}

fn boolean_names(script: &Script) -> Vec<String> {
    let mut names = BTreeSet::new();
    for assertion in script.assertions() {
        collect_booleans(assertion, &mut names);
    }
    names.into_iter().collect()
}

fn collect_booleans(formula: &Formula, names: &mut BTreeSet<String>) {
    match formula {
        Formula::Name(name) => {
            names.insert(name.clone());
        }
        Formula::Not(inner) => collect_booleans(inner, names),
        Formula::And(items) | Formula::Or(items) => {
            for item in items {
                collect_booleans(item, names);
            }
        }
        Formula::Implies(left, right) => {
            collect_booleans(left, names);
            collect_booleans(right, names);
        }
        Formula::True
        | Formula::False
        | Formula::Le(_, _)
        | Formula::Lt(_, _)
        | Formula::Ge(_, _)
        | Formula::Gt(_, _)
        | Formula::Eq(_, _) => {}
    }
}

fn context(script: &Script, atoms: &[Linear], state: &State) -> Result<Context, CertError> {
    let mut inequalities = Vec::new();
    for atom in atoms {
        if let Some(value) = state.comparisons.get(atom) {
            let linear = if *value {
                atom.clone()
            } else {
                atom.negated()?
            };
            inequalities.push(Inequality {
                linear,
                weights: single_weight(inequalities.len()),
            });
        }
    }
    for linear in &state.integer_facts {
        inequalities.push(Inequality {
            linear: linear.clone(),
            weights: single_weight(inequalities.len()),
        });
    }
    let mut complete = true;
    let mut false_reference = None;
    for assertion in script.assertions() {
        match simplify(assertion, &state.booleans, &state.comparisons)? {
            Formula::True => {}
            Formula::False => {
                let reference = inequalities.len();
                inequalities.push(Inequality {
                    linear: Linear::constant(1),
                    weights: single_weight(reference),
                });
                false_reference = Some(reference);
                complete = true;
                break;
            }
            _ => complete = false,
        }
    }
    Ok(Context {
        inequalities,
        false_reference,
        complete,
    })
}

fn single_weight(reference: usize) -> BTreeMap<usize, i128> {
    let mut weights = BTreeMap::new();
    weights.insert(reference, 1);
    weights
}

fn integer_bound(name: &str, bound: i128, low: bool) -> Result<Linear, CertError> {
    let mut coefficients = BTreeMap::new();
    coefficients.insert(name.to_owned(), if low { 1 } else { -1 });
    Ok(Linear {
        constant: if low {
            bound.checked_neg().ok_or(CertError::Arithmetic)?
        } else {
            bound.checked_add(1).ok_or(CertError::Arithmetic)?
        },
        coefficients,
    })
}

fn variables(inequalities: &[Inequality]) -> Vec<String> {
    let mut variables = BTreeSet::new();
    for inequality in inequalities {
        variables.extend(inequality.linear.coefficients.keys().cloned());
    }
    variables.into_iter().collect()
}

fn finite_bounds(script: &Script, inequalities: &[Inequality]) -> Result<bool, CertError> {
    for declaration in script.declarations() {
        if declaration.sort != Sort::Int {
            continue;
        }
        let mut rows = inequalities.to_vec();
        for name in variables(inequalities) {
            if name != declaration.name {
                rows = eliminate_row_variable(&rows, &name)?;
            }
        }
        let mut lower = false;
        let mut upper = false;
        for row in &rows {
            let coefficient = row.linear.coefficient(&declaration.name);
            lower |= coefficient < 0;
            upper |= coefficient > 0;
        }
        if !lower || !upper {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Fourier-Motzkin elimination with a provenance weight for every source row.
fn contradiction(inequalities: &[Inequality]) -> Result<Option<Vec<(usize, i128)>>, CertError> {
    let mut rows = inequalities.to_vec();
    let variables = variables(inequalities);
    for name in variables {
        rows = eliminate_row_variable(&rows, &name)?;
        if let Some(weights) = constant_contradiction(&rows)? {
            return Ok(Some(weights));
        }
        if rows.len() > DEFAULT_FUEL {
            return Err(CertError::TooLarge);
        }
    }
    constant_contradiction(&rows)
}

fn eliminate_row_variable(rows: &[Inequality], name: &str) -> Result<Vec<Inequality>, CertError> {
    let mut lower = Vec::new();
    let mut upper = Vec::new();
    let mut result = Vec::new();
    for row in rows {
        let coefficient = row.linear.coefficient(name);
        if coefficient > 0 {
            upper.push(row);
        } else if coefficient < 0 {
            lower.push(row);
        } else {
            result.push(row.clone());
        }
    }
    if lower.is_empty() || upper.is_empty() {
        return Ok(result);
    }
    for low in lower {
        for high in &upper {
            let low_coefficient = low.linear.coefficient(name);
            let high_coefficient = high.linear.coefficient(name);
            let low_scale = high_coefficient;
            let high_scale = low_coefficient.checked_neg().ok_or(CertError::Arithmetic)?;
            let linear = low
                .linear
                .scale(low_scale)?
                .add(&high.linear.scale(high_scale)?)?;
            if linear.coefficient(name) != 0 {
                return Err(CertError::Arithmetic);
            }
            let weights = combine_weights(&low.weights, low_scale, &high.weights, high_scale)?;
            result.push(Inequality { linear, weights });
        }
    }
    Ok(result)
}

fn combine_weights(
    left: &BTreeMap<usize, i128>,
    left_scale: i128,
    right: &BTreeMap<usize, i128>,
    right_scale: i128,
) -> Result<BTreeMap<usize, i128>, CertError> {
    let mut result = BTreeMap::new();
    for (weights, scale) in [(left, left_scale), (right, right_scale)] {
        for (reference, weight) in weights {
            let value = weight.checked_mul(scale).ok_or(CertError::Arithmetic)?;
            let old = result.get(reference).copied().unwrap_or(0_i128);
            let value = old.checked_add(value).ok_or(CertError::Arithmetic)?;
            result.insert(*reference, value);
        }
    }
    result.retain(|_, weight| *weight != 0);
    Ok(result)
}

fn constant_contradiction(rows: &[Inequality]) -> Result<Option<Vec<(usize, i128)>>, CertError> {
    for row in rows {
        if row.linear.coefficients.is_empty() && row.linear.constant > 0 {
            let mut weights: Vec<(usize, i128)> = row
                .weights
                .iter()
                .map(|(reference, weight)| (*reference, *weight))
                .collect();
            weights.sort_by_key(|(reference, _)| *reference);
            if weights.iter().any(|(_, weight)| *weight < 0) {
                return Err(CertError::Arithmetic);
            }
            return Ok(Some(weights));
        }
    }
    Ok(None)
}

/// Find a rational point by recursive projection and back-substitution.
fn rational_model(
    inequalities: &[Inequality],
    variables: &[String],
) -> Result<Option<BTreeMap<String, Rational>>, CertError> {
    let rows: Vec<Linear> = inequalities
        .iter()
        .map(|inequality| inequality.linear.clone())
        .collect();
    solve_rational(&rows, variables)
}

fn solve_rational(
    rows: &[Linear],
    variables: &[String],
) -> Result<Option<BTreeMap<String, Rational>>, CertError> {
    for row in rows {
        if row.coefficients.is_empty() && row.constant > 0 {
            return Ok(None);
        }
    }
    let Some((name, remaining)) = variables.split_first() else {
        return Ok(Some(BTreeMap::new()));
    };
    let projected = eliminate_linear_variable(rows, name)?;
    let Some(model) = solve_rational(&projected, remaining)? else {
        return Ok(None);
    };
    let mut lower: Option<Rational> = None;
    let mut upper: Option<Rational> = None;
    for row in rows {
        let coefficient = row.linear_coefficient(name);
        if coefficient == 0 {
            continue;
        }
        let rest = evaluate_without(row, name, &model)?;
        let bound = Rational::new(
            rest.numerator()
                .checked_neg()
                .ok_or(CertError::Arithmetic)?,
            rest.denominator(),
        )?
        .checked_div(Rational::from_int(coefficient))?;
        if coefficient > 0 {
            upper = Some(match upper {
                Some(old) if old.cmp(bound)? == std::cmp::Ordering::Greater => bound,
                Some(old) => old,
                None => bound,
            });
        } else {
            lower = Some(match lower {
                Some(old) if old.cmp(bound)? == std::cmp::Ordering::Less => bound,
                Some(old) => old,
                None => bound,
            });
        }
    }
    if let (Some(low), Some(high)) = (lower, upper)
        && low.cmp(high)? == std::cmp::Ordering::Greater
    {
        return Ok(None);
    }
    let value = lower.or(upper).unwrap_or(Rational::ZERO);
    let mut result = model;
    result.insert(name.clone(), value);
    Ok(Some(result))
}

trait LinearCoefficient {
    fn linear_coefficient(&self, name: &str) -> i128;
}

impl LinearCoefficient for Linear {
    fn linear_coefficient(&self, name: &str) -> i128 {
        self.coefficient(name)
    }
}

fn evaluate_without(
    row: &Linear,
    excluded: &str,
    model: &BTreeMap<String, Rational>,
) -> Result<Rational, CertError> {
    let mut result = Rational::from_int(row.constant);
    for (name, coefficient) in &row.coefficients {
        if name == excluded {
            continue;
        }
        let value = model.get(name).ok_or(CertError::Arithmetic)?;
        result = result.checked_add(value.checked_mul(Rational::from_int(*coefficient))?)?;
    }
    Ok(result)
}

fn eliminate_linear_variable(rows: &[Linear], name: &str) -> Result<Vec<Linear>, CertError> {
    let mut lower = Vec::new();
    let mut upper = Vec::new();
    let mut result = Vec::new();
    for row in rows {
        let coefficient = row.coefficient(name);
        if coefficient > 0 {
            upper.push(row);
        } else if coefficient < 0 {
            lower.push(row);
        } else {
            result.push(row.clone());
        }
    }
    if lower.is_empty() || upper.is_empty() {
        return Ok(result);
    }
    for low in lower {
        for high in &upper {
            let low_scale = high.coefficient(name);
            let high_scale = low
                .coefficient(name)
                .checked_neg()
                .ok_or(CertError::Arithmetic)?;
            result.push(low.scale(low_scale)?.add(&high.scale(high_scale)?)?);
        }
    }
    Ok(result)
}

fn integer_values(
    script: &Script,
    state: &State,
    model: &BTreeMap<String, Rational>,
) -> Result<BTreeMap<String, Value>, CertError> {
    let mut values = BTreeMap::new();
    for declaration in script.declarations() {
        match declaration.sort {
            Sort::Bool => {
                let value = state
                    .booleans
                    .get(&declaration.name)
                    .copied()
                    .unwrap_or(false);
                values.insert(declaration.name.clone(), Value::Bool(value));
            }
            Sort::Int => {
                let value = model
                    .get(&declaration.name)
                    .copied()
                    .unwrap_or(Rational::ZERO);
                if value.denominator() != 1 {
                    return Err(CertError::Arithmetic);
                }
                values.insert(declaration.name.clone(), Value::Int(value.numerator()));
            }
        }
    }
    Ok(values)
}

fn render(node: &Node) -> Result<String, CertError> {
    let mut output = String::from("(tree");
    render_into(node, &mut output)?;
    output.push(')');
    Ok(output)
}

fn render_into(node: &Node, output: &mut String) -> Result<(), CertError> {
    match node {
        Node::Leaf(weights) => {
            output.push_str(" (leaf");
            for (reference, weight) in weights {
                write!(output, " ({reference} {weight})").map_err(|_| CertError::TooLarge)?;
            }
            output.push(')');
        }
        Node::Bool {
            name,
            positive,
            negative,
        } => {
            write!(output, " (bool {name}").map_err(|_| CertError::TooLarge)?;
            render_into(positive, output)?;
            render_into(negative, output)?;
            output.push(')');
        }
        Node::Le {
            atom,
            positive,
            negative,
        } => {
            write!(output, " (le {atom}").map_err(|_| CertError::TooLarge)?;
            render_into(positive, output)?;
            render_into(negative, output)?;
            output.push(')');
        }
        Node::Integer {
            name,
            bound,
            low,
            high,
        } => {
            write!(output, " (int {name} {bound}").map_err(|_| CertError::TooLarge)?;
            render_into(low, output)?;
            render_into(high, output)?;
            output.push(')');
        }
    }
    Ok(())
}
