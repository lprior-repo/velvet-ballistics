use super::*;
const EXAMPLE: &str = include_str!("../../examples/dense/gate.vl");
fn strict(term: &str) -> String {
    EXAMPLE.replace("in.clean&&(in.owner||in.review)&&in.tests", term)
}

#[test]
fn both_permitted_policies_execute() -> Check<()> {
    if verify(EXAMPLE)? != 0xa800 || verify(&strict("in.clean&&in.review&&in.tests"))? != 0xa000 {
        return Err("wrong acceptance table".into());
    }
    Ok(())
}

#[test]
fn valid_syntax_wrong_policy() -> Check<()> {
    for (source, code) in [
        (strict("in.clean&&in.tests"), "E_UNSAFE"),
        (strict("in.clean&&in.owner&&in.tests"), "E_BLOCKED"),
    ] {
        match verify(&source) {
            Err(e) if e.starts_with(code) => {}
            other => return Err(format!("{source} {other:?}")),
        }
    }
    Ok(())
}

#[test]
fn reject_ambiguous_or_excess_source() -> Check<()> {
    for source in [
        "qa1 ",
        "qa1 clean  tests",
        "qa1 tests clean",
        "qa1 clean|clean",
        "qa1 owner|clean",
        "qa1 clean clean|tests",
        "qa1 tests\n",
        "qa1 shell",
        "qa2 clean",
        "qa1 |tests",
        "qa1 clean|",
        "qa1 clean\ttests",
        "qa1 clеan",
        &"a".repeat(161),
    ] {
        if parse(source).is_ok() {
            return Err(format!("accepted {source:?}"));
        }
    }
    Ok(())
}

fn candidate(set: u16) -> String {
    let mut words = Vec::new();
    for mask in 1u8..16 {
        if set & (1 << (mask - 1)) != 0 {
            let names = NAMES
                .iter()
                .enumerate()
                .filter_map(|(i, &name)| (mask & (1 << i) != 0).then_some(name))
                .collect::<Vec<_>>();
            words.push(names.join("|"));
        }
    }
    words.sort();
    format!("qa1 {}", words.join(" "))
}

fn full_table(source: &str, clauses: &[u8]) -> Check<u16> {
    let plan = lower(clauses)?;
    let mut table = 0;
    for bits in 0..16 {
        let actual = evaluate(&plan, bits)?;
        if actual != clauses.iter().all(|m| bits & m != 0) {
            return Err(format!("mismatch {source} row {bits}"));
        }
        if actual {
            table |= 1 << bits;
        }
    }
    Ok(table)
}

#[test]
fn all_canonical_programs_against_the_engine() -> Check<()> {
    let mut seen = std::collections::BTreeSet::new();
    let mut accepted = Vec::new();
    for set in 1..32768 {
        let source = candidate(set);
        let Ok(clauses) = parse(&source) else {
            continue;
        };
        let source = surface::render(&clauses);
        let table = full_table(&source, &clauses)?;
        if !seen.insert(table) {
            return Err(format!("duplicate behavior {source}"));
        }
        match verify(&source) {
            Ok(t) if t == table => accepted.push((t, source)),
            Err(e) if e.starts_with("E_UNSAFE") || e.starts_with("E_BLOCKED") => {}
            other => return Err(format!("{source} {other:?}")),
        }
    }
    check_mask(seen.len(), accepted)
}

fn check_mask(count: usize, mut accepted: Vec<(u16, String)>) -> Check<()> {
    accepted.sort_unstable();
    let [(0xa000, review), (0xa800, owner)] = accepted.as_slice() else {
        return Err("unexpected policy tables".into());
    };
    let head = owner
        .chars()
        .zip(review.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a)
        .collect::<String>();
    let a = owner.strip_prefix(&head).ok_or("missing prefix")?;
    let b = review.strip_prefix(&head).ok_or("missing prefix")?;
    let grammar = format!("root ::= {head:?} ({a:?} | {b:?})\n");
    if count != 166 || grammar != include_str!("../../examples/dense/gate.gbnf") {
        return Err(format!("count={count} expected {grammar}"));
    }
    Ok(())
}

#[test]
fn strict_frame_and_condition_are_closed() -> Check<()> {
    for bad in [
        EXAMPLE.replace("uses=[]", "uses=[x]"),
        EXAMPLE.replace("  else", " else"),
        EXAMPLE.replace("to=1s", "to=0s"),
        EXAMPLE.replace("  else succeed=false\n", ""),
        strict("in.tests||in.clean"),
        strict("(in.tests)"),
        strict("in.tests&&uuid()"),
        strict("in.clean in.tests"),
        strict("in.secret"),
        format!("{EXAMPLE}node extra\n"),
    ] {
        if surface::read(&bad).is_ok() {
            return Err("invalid strict program accepted".into());
        }
    }
    Ok(())
}

#[test]
fn every_mask_and_row_is_checked() -> Check<()> {
    for table in 0..=u16::MAX {
        let valid = (0..16).all(|row| contract(row, table & (1 << row) != 0).is_ok());
        match kernel::Gate::admit(table) {
            Ok(gate) if valid => check_rows(&gate, table)?,
            Err(_) if !valid => {}
            _ => return Err(format!("admission mismatch {table:04x}")),
        }
    }
    Ok(())
}

fn check_rows(gate: &kernel::Gate, table: u16) -> Check<()> {
    for row in 0..=u8::MAX {
        let expected = if row < 16 {
            Ok(table & (1 << row) != 0)
        } else {
            Err(kernel::Fault::InvalidRow)
        };
        if gate.decide(row) != expected {
            return Err(format!("unexpected row {row}"));
        }
    }
    Ok(())
}

#[test]
fn explicit_shape_limits() -> Check<()> {
    for (expr, code) in [
        (
            "in.clean&&in.clean&&in.clean&&in.clean&&in.clean&&in.clean&&in.clean",
            "E_CLAUSES",
        ),
        (
            "(in.clean||in.owner||in.review||in.tests||in.tests)",
            "E_WIDTH",
        ),
    ] {
        if surface::read(&strict(expr)) != Err(code.into()) {
            return Err("wrong shape error".into());
        }
    }
    Ok(())
}

fn verify(text: &str) -> Check<u16> {
    compile(text.as_bytes()).map(|gate| gate.mask())
}

#[test]
fn compiler_checks_source_before_lowering() -> Check<()> {
    for (data, code) in [(vec![0; 1025], "E_SIZE"), (vec![255], "E_UTF8")] {
        if compile(&data).err().as_deref() != Some(code) {
            return Err("wrong source fault".into());
        }
    }
    Ok(())
}
