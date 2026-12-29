//! Source-only discovery. Named Next branches are not measured Rust coverage,
//! and a v1 binding may deliberately name an umbrella operator instead.
use super::{action_source, definitions, identifiers, parse_action_bindings};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

type Actions = BTreeSet<String>;
type Inventory = BTreeMap<String, Actions>;

// Strip strings and nested TLA+ comments before looking for names or primes.
// Preserve indentation and newlines for the existing operator parser.
fn code(source: &str) -> String {
    let mut chars = source.chars().peekable();
    let mut out = String::new();
    let mut depth = 0_usize;
    let mut quoted = false;
    while let Some(ch) = chars.next() {
        match (ch, chars.peek().copied()) {
            ('\n', _) => out.push(ch),
            ('\\', _) if quoted => {
                chars.next();
            }
            ('"', _) if depth == 0 => {
                quoted = !quoted;
                out.push(' ');
            }
            _ if quoted => {}
            ('(', Some('*')) => {
                chars.next();
                depth = depth.saturating_add(1);
                out.push(' ');
            }
            ('*', Some(')')) if depth > 0 => {
                chars.next();
                depth = depth.saturating_sub(1);
            }
            _ if depth > 0 => {}
            ('\\', Some('*')) => while chars.next_if(|c| *c != '\n').is_some() {},
            _ => out.push(ch),
        }
    }
    out
}

// Follow aliases, stopping at named primed steps rather than their helpers.
// An inline Next can have no named leaves. Keep its model in the inventory.
fn discover(source: &str) -> Actions {
    let source = code(source);
    let mut operators = definitions(&source);
    if !operators.contains_key("Next") {
        // A uniformly indented operator block still has relative continuations.
        let prefix = source.lines().find_map(|line| {
            let (header, _) = line.split_once("==")?;
            header
                .trim_end()
                .strip_suffix("Next")
                .filter(|prefix| prefix.trim().is_empty())
        });
        if let Some(indent) = prefix {
            let lines: Vec<_> = source
                .lines()
                .map(|line| line.strip_prefix(indent).unwrap_or(line))
                .collect();
            operators = definitions(&lines.join("\n"));
        }
    }
    leaves("Next", &operators, &mut Inventory::new())
}

fn leaves(name: &str, operators: &BTreeMap<String, String>, memo: &mut Inventory) -> Actions {
    let Some(body) = operators.get(name) else {
        return Actions::new();
    };
    if let Some(cached) = memo.get(name) {
        return cached.clone();
    }
    if name != "Next" && body.contains('\'') {
        return Actions::from([name.to_owned()]);
    }
    // Break cycles while expanding the named alternatives.
    memo.insert(name.to_owned(), Actions::new());
    let names = identifiers(body);
    let mut found: Actions = names
        .iter()
        .flat_map(|id| leaves(id, operators, memo))
        .collect();
    if found.is_empty() && name != "Next" && names.contains("UNCHANGED") {
        found.insert(name.to_owned());
    }
    memo.insert(name.to_owned(), found.clone());
    found
}

fn inventory() -> Result<Inventory, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    parse_action_bindings(super::super::ACTION_BINDINGS)?
        .into_keys()
        .map(|model| {
            let (_, source) = action_source(&root, &model)?;
            Ok((model, discover(&source)))
        })
        .collect()
}

fn missing(expected: &Inventory, proposed: &Inventory) -> Vec<String> {
    let mut omissions = Vec::new();
    for (model, actions) in expected {
        if let Some(listed) = proposed.get(model) {
            for name in actions.difference(listed) {
                omissions.push(format!("{model}.{name}"));
            }
        } else {
            omissions.push(model.clone());
        }
    }
    omissions
}

#[test]
fn aliases_and_comments_do_not_hide_a_refusal() {
    let source = r#"---- MODULE Sample ----
Accept(n) == x' = n
Refuse == UNCHANGED x
Ghost == x' = 42
Dormant == x' = 99
Decoy == "Ghost'" \* Dormant
Choose == Accept(1) \/ Refuse
Wrapper == Choose \/ Decoy \/ UNCHANGED x (* Ghost (* nested *) Dormant *)
Next == Wrapper \/ Choose
===="#;
    let expected = Inventory::from([("Sample".into(), discover(source))]);
    let proposed = Inventory::from([("Sample".into(), Actions::from(["Accept".into()]))]);
    assert_eq!(missing(&expected, &proposed), ["Sample.Refuse"]);
    assert_eq!(
        expected.get("Sample"),
        Some(&Actions::from(["Accept".into(), "Refuse".into()]))
    );
}

#[test]
fn nested_choices_require_both_primed_and_unchanged_leaves() {
    let source = r#"---- MODULE Nested ----
VARIABLE x
  Advance == x' = TRUE
  Wait == UNCHANGED x
  Dormant == x' = FALSE
  Choose == /\ x \in BOOLEAN
            /\ (\/ (~x /\ Advance)
                \/ (x /\ Wait))
  Next == Choose
===="#;
    let actions = discover(source);
    assert_eq!(actions, Actions::from(["Advance".into(), "Wait".into()]));
    let expected = Inventory::from([("Nested".into(), actions)]);
    for (kept, omitted) in [("Advance", "Nested.Wait"), ("Wait", "Nested.Advance")] {
        let proposal = Inventory::from([("Nested".into(), Actions::from([kept.into()]))]);
        assert_eq!(missing(&expected, &proposal), [omitted]);
    }
}

#[test]
fn live_domain_detects_an_omitted_action_and_an_omitted_model() -> Result<(), String> {
    let expected = inventory()?;
    let models = parse_action_bindings(super::super::ACTION_BINDINGS)?;
    if expected.keys().ne(models.keys()) {
        return Err("discovery lost a configured model".into());
    }
    let boundary = ["Idle", "Request", "Resolve", "Schedule"].map(String::from);
    if expected.get("ActionBoundary") != Some(&Actions::from(boundary)) {
        return Err(format!(
            "wrong ActionBoundary branches: {:?}",
            expected.get("ActionBoundary")
        ));
    }
    let mut proposed = expected.clone();
    proposed
        .get_mut("ActionBoundary")
        .ok_or("missing ActionBoundary")?
        .remove("Resolve");
    if missing(&expected, &proposed) != ["ActionBoundary.Resolve"] {
        return Err("omitted resolution was not identified".into());
    }
    proposed.remove("ActionBoundary");
    if missing(&expected, &proposed) != ["ActionBoundary"] {
        return Err("omitted model was not identified".into());
    }
    Ok(())
}

#[path = "discovery/alternatives.rs"]
mod alternatives;
