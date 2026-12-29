#![forbid(unsafe_code)]

use crate::{CompileError, CompileErrors, StepAst, StepPrimitive};

pub(in crate::mod_compile_lowering) fn validate_for_each_capture(
    variable: &str,
    body: &[StepAst],
) -> Result<(), CompileErrors> {
    validate_capture(variable, body)
}

pub(in crate::mod_compile_lowering) fn validate_reduce_capture(
    variable: &str,
    each: Option<&str>,
    body: &[StepAst],
) -> Result<(), CompileErrors> {
    if let Some(each) = each {
        if each == variable {
            return Err(duplicate(each));
        }
        // The legacy public-name list reserves only the aliases aggregate and
        // parallel. Enforce the canonical spellings for the new binding alone.
        if matches!(each, "reduce" | "together") {
            return Err(CompileErrors(vec![CompileError::InvalidName {
                field: "reduce.each",
                value: each.into(),
            }]));
        }
        crate::mod_compile_validation::validate_public_name("reduce.each", each)
            .map_err(|error| CompileErrors(vec![error]))?;
        validate_capture_bindings(&[variable, each], body)
    } else {
        validate_capture(variable, body)
    }
}

pub(in crate::mod_compile_lowering) fn validate_capture(
    variable: &str,
    body: &[StepAst],
) -> Result<(), CompileErrors> {
    validate_capture_bindings(&[variable], body)
}

fn validate_capture_bindings(enclosing: &[&str], body: &[StepAst]) -> Result<(), CompileErrors> {
    walk_body(body, enclosing)
}

fn duplicate(name: &str) -> CompileErrors {
    CompileErrors(vec![CompileError::DuplicateOutputName {
        name: name.into(),
    }])
}

fn walk_body<'a>(body: &'a [StepAst], enclosing: &[&'a str]) -> Result<(), CompileErrors> {
    enum Frame<'a> {
        Body {
            steps: &'a [StepAst],
            index: usize,
            enclosing: Vec<&'a str>,
        },
        Choose {
            branches: &'a [crate::ChooseBranch],
            index: usize,
            enclosing: Vec<&'a str>,
        },
        Together {
            branches: &'a [crate::TogetherBranch],
            index: usize,
            enclosing: Vec<&'a str>,
        },
    }
    enum Op<'a> {
        Pop,
        Push(Frame<'a>),
        LeafCheck { name: &'a str },
        Nothing,
    }
    let mut stack = vec![Frame::Body {
        steps: body,
        index: 0,
        enclosing: enclosing.to_vec(),
    }];
    loop {
        let op = match stack.last_mut() {
            None => return Ok(()),
            Some(Frame::Body {
                steps,
                index,
                enclosing,
            }) => match steps.get(*index) {
                None => Op::Pop,
                Some(step) => {
                    *index = index.checked_add(1).ok_or_else(|| {
                        CompileErrors(vec![CompileError::StepIndexOutOfRange { value: *index }])
                    })?;
                    if enclosing.contains(&step.id.as_str()) {
                        return Err(duplicate(&step.id));
                    }
                    match &step.primitive {
                        StepPrimitive::Set { output, .. } => Op::LeafCheck {
                            name: output.as_str(),
                        },
                        StepPrimitive::ForEach { variable, body, .. }
                        | StepPrimitive::Collect { variable, body, .. }
                        | StepPrimitive::Aggregate { variable, body, .. } => {
                            check_binding(variable, enclosing)?;
                            let mut nested = enclosing.clone();
                            nested.push(variable.as_str());
                            if let StepPrimitive::Aggregate {
                                each: Some(item), ..
                            } = &step.primitive
                            {
                                check_binding(item, &nested)?;
                                nested.push(item.as_str());
                            }
                            Op::Push(Frame::Body {
                                steps: body,
                                index: 0,
                                enclosing: nested,
                            })
                        }
                        StepPrimitive::Repeat { body, .. } => Op::Push(Frame::Body {
                            steps: body,
                            index: 0,
                            enclosing: enclosing.clone(),
                        }),
                        StepPrimitive::Choose { branches, .. } => Op::Push(Frame::Choose {
                            branches,
                            index: 0,
                            enclosing: enclosing.clone(),
                        }),
                        StepPrimitive::Together { branches } => Op::Push(Frame::Together {
                            branches,
                            index: 0,
                            enclosing: enclosing.clone(),
                        }),
                        _ => Op::Nothing,
                    }
                }
            },
            Some(Frame::Choose {
                branches,
                index,
                enclosing,
            }) => match branches.get(*index) {
                None => Op::Pop,
                Some(branch) => {
                    *index = index.checked_add(1).ok_or_else(|| {
                        CompileErrors(vec![CompileError::StepIndexOutOfRange { value: *index }])
                    })?;
                    Op::Push(Frame::Body {
                        steps: &branch.steps,
                        index: 0,
                        enclosing: enclosing.clone(),
                    })
                }
            },
            Some(Frame::Together {
                branches,
                index,
                enclosing,
            }) => match branches.get(*index) {
                None => Op::Pop,
                Some(branch) => {
                    *index = index.checked_add(1).ok_or_else(|| {
                        CompileErrors(vec![CompileError::StepIndexOutOfRange { value: *index }])
                    })?;
                    Op::Push(Frame::Body {
                        steps: &branch.steps,
                        index: 0,
                        enclosing: enclosing.clone(),
                    })
                }
            },
        };
        match op {
            Op::Pop => {
                stack.pop();
            }
            Op::Push(frame) => stack.push(frame),
            Op::LeafCheck { name } => {
                let enclosing: &[&str] = match stack.last() {
                    Some(Frame::Body { enclosing, .. })
                    | Some(Frame::Choose { enclosing, .. })
                    | Some(Frame::Together { enclosing, .. }) => enclosing,
                    None => &[],
                };
                check_binding(name, enclosing)?;
            }
            Op::Nothing => {}
        }
    }
}

fn check_binding(name: &str, enclosing: &[&str]) -> Result<(), CompileErrors> {
    if enclosing.contains(&name) {
        Err(duplicate(name))
    } else {
        Ok(())
    }
}
