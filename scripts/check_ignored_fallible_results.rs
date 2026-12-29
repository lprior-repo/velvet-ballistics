//! Finds production code that throws the error of a fallible call away.
mod check_ignored_fallible_results_allow;
mod check_ignored_fallible_results_cases;
mod check_ignored_fallible_results_journal;
mod check_ignored_fallible_results_rules;
mod check_test_ownership;
mod gate_fixture;
mod production_graph;

use check_ignored_fallible_results_allow::{allowed, judge};
use production_graph::{Graph, Source};
use std::fs;
use std::path::Path;

const ALLOW: &str = "scripts/ignored-fallible-results.allow";

struct Found {
    class: &'static str,
    offset: usize,
}

fn findings(source: &Source) -> Result<Vec<Found>, String> {
    let tokens = check_test_ownership::lexer_tokens(&source.text);
    let shipped = tokens
        .iter()
        .enumerate()
        .filter(|(_, token)| !source.is_test(token.start));
    let mut found: Vec<_> = shipped
        .flat_map(|(index, token)| {
            let hit = check_ignored_fallible_results_rules::RULES
                .iter()
                .filter(|(_, rule)| rule(&tokens, index))
                .collect::<Vec<_>>();
            hit.into_iter().map(|(class, _)| Found {
                class,
                offset: token.start,
            })
        })
        .collect();
    check_ignored_fallible_results_journal::inspect(source, &mut found)?;
    found.sort_by_key(|f| f.offset);
    Ok(found)
}

/// `path|class|line|text` for every finding.
fn rows(graph: &Graph) -> Result<Vec<[String; 4]>, String> {
    let mut out = Vec::new();
    for (path, source) in &graph.production {
        for found in findings(source).map_err(|e| format!("{path}: {e}"))? {
            let line = source.line(found.offset);
            let text = source
                .text
                .lines()
                .nth(line.saturating_sub(1))
                .unwrap_or_default()
                .trim();
            out.push([
                path.clone(),
                found.class.to_owned(),
                line.to_string(),
                text.to_owned(),
            ]);
        }
    }
    Ok(out)
}

fn main() -> Result<(), String> {
    if !check_ignored_fallible_results_cases::run() {
        return Err("self-test failed".to_owned());
    }
    println!("FixturePass: ignored fallible results");
    let list = fs::read_to_string(ALLOW).map_err(|error| format!("{ALLOW}: {error}"))?;
    let graph = production_graph::load(Path::new("."))?;
    let (justified, violations) = judge(&rows(&graph)?, &allowed(&list)?);
    justified
        .iter()
        .chain(&violations)
        .for_each(|row| println!("{row}"));
    println!(
        "ScanSummary|production={}|violations={}|justified={}",
        graph.production.len(),
        violations.len(),
        justified.len()
    );
    if violations.is_empty() {
        println!("NoViolationFound");
        return Ok(());
    }
    std::process::exit(2);
}
