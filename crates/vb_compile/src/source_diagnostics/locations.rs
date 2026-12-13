use super::DiagnosticSpan;
use crate::CompileError as E;
use saphyr_parser::{Event, Parser, Span};
use std::collections::BTreeMap;
use vb_yaml::{YamlError, yaml_limits::YamlLimits};

#[derive(Default)]
pub(super) struct Locations {
    paths: BTreeMap<String, DiagnosticSpan>,
    parse_error: Option<DiagnosticSpan>,
    last_step: Option<usize>,
}

struct Container {
    path: String,
    sequence: Option<usize>,
    key: Option<String>,
    start: DiagnosticSpan,
}

impl Locations {
    pub(super) fn new(source: &[u8]) -> Self {
        let mut index = Self::default();
        let limits = YamlLimits::default();
        if source.len() > limits.max_source_bytes {
            return index;
        }
        let Ok(text) = std::str::from_utf8(source) else {
            return index;
        };
        let mut parser = Parser::new_from_str(text.trim_start_matches('\u{feff}'));
        let mut stack = Vec::new();
        for _ in 0..limits.max_nodes.saturating_mul(3).saturating_add(4) {
            let Some(next) = parser.next_event() else {
                break;
            };
            match next {
                Ok((event, mark)) => {
                    if !index.visit(&mut stack, event, mark)
                        || stack.len() > usize::from(limits.max_depth)
                    {
                        break;
                    }
                }
                Err(error) => {
                    index.parse_error = Some(DiagnosticSpan::point(
                        error.marker().line(),
                        error.marker().col().saturating_add(1),
                    ));
                    break;
                }
            }
        }
        index
    }

    fn visit(&mut self, stack: &mut Vec<Container>, event: Event<'_>, mark: Span) -> bool {
        let sequence = match &event {
            Event::MappingStart(..) => Some(None),
            Event::SequenceStart(..) => Some(Some(0)),
            Event::MappingEnd | Event::SequenceEnd => {
                if let Some(mut finished) = stack.pop() {
                    finished.start.extend(mark);
                    self.paths.insert(finished.path, finished.start);
                }
                return true;
            }
            Event::DocumentEnd => return false,
            Event::Scalar(..) | Event::Alias(_) => None,
            _ => return true,
        };
        let path = if let Some(parent) = stack.last_mut() {
            if let Some(index) = parent.sequence {
                if parent.path == "$.steps" {
                    self.last_step = Some(index);
                }
                parent.sequence = index.checked_add(1);
                format!("{}[{index}]", parent.path)
            } else if let Some(key) = parent.key.take() {
                format!("{}.{key}", parent.path)
            } else {
                let Event::Scalar(key, ..) = event else {
                    return false;
                };
                if !safe_key(&key) {
                    return false;
                }
                parent.key = Some(key.into_owned());
                return true;
            }
        } else {
            String::from("$")
        };
        if path.len() > 512 {
            return false;
        }
        let start = DiagnosticSpan::token(mark);
        if let Some(sequence) = sequence {
            stack.push(Container {
                path,
                sequence,
                key: None,
                start,
            });
        } else {
            self.paths.insert(path, start);
        }
        true
    }

    fn at(&self, mut path: String) -> (String, DiagnosticSpan) {
        while !self.paths.contains_key(&path) {
            let Some(split) = path.rfind(['.', '[']) else {
                break;
            };
            path.truncate(split);
        }
        let span = self
            .paths
            .get(&path)
            .copied()
            .or(self.parse_error)
            .unwrap_or_else(|| DiagnosticSpan::point(1, 1));
        (path, span)
    }

    fn step(&self, step: usize, field: &str) -> (String, DiagnosticSpan) {
        let base = format!("$.steps[{step}]");
        if field.is_empty() || !field.split('.').all(safe_key) {
            return self.at(base);
        }
        let direct = format!("{base}.{field}");
        if self.paths.contains_key(&direct) {
            return self.at(direct);
        }
        let suffix = format!(".{field}");
        let prefix = format!("{base}.");
        let mut nested = self
            .paths
            .range(prefix.clone()..)
            .take_while(|(path, _)| path.starts_with(&prefix))
            .filter(|(path, _)| path.ends_with(&suffix));
        if let (Some((path, span)), None) = (nested.next(), nested.next()) {
            return (path.clone(), *span);
        }
        self.at(direct)
    }

    pub(super) fn compile(&self, error: &E) -> (String, DiagnosticSpan) {
        match error {
            E::Parse(error) => point(
                error.marker().line(),
                error.marker().col().saturating_add(1),
            ),
            E::NonStringKey { mark }
            | E::DuplicateKey { mark, .. }
            | E::AliasForbidden { mark }
            | E::AnchorForbidden { mark }
            | E::MergeKeyForbidden { mark }
            | E::TagForbidden { mark }
                if mark.available =>
            {
                point(mark.line, mark.column.saturating_add(1))
            }
            E::InvalidVersion { .. } => self.at("$.version".into()),
            E::InvalidTriggerCount { .. } | E::UnknownTriggerKind { .. } => {
                self.at("$.when".into())
            }
            E::TriggerShape { trigger, .. } if safe_key(trigger) => {
                self.at(format!("$.when.{trigger}"))
            }
            E::MissingTriggerField { trigger, .. } => self.at(format!("$.when.{trigger}")),
            E::InvalidTriggerField { trigger, field, .. } => {
                self.at(format!("$.when.{trigger}.{field}"))
            }
            E::UnknownTriggerField { trigger, field } if safe_key(field) => {
                self.at(format!("$.when.{trigger}.{field}"))
            }
            E::InvalidName { field, .. }
            | E::FieldShape { field, .. }
            | E::TypeMismatch { field, .. }
            | E::UnsupportedTopLevelDeclaration { field }
            | E::SecretTaintLeak { field } => self.at(format!("$.{field}")),
            E::UnknownTopLevelField { field } if safe_key(field) => self.at(format!("$.{field}")),
            E::InvalidInputSchema { .. }
            | E::UnknownInputSchemaField { .. }
            | E::DuplicateInputName { .. } => self.at("$.inputs".into()),
            E::EmptySteps | E::DuplicateStepId { .. } | E::DuplicateOutputName { .. } => {
                self.at("$.steps".into())
            }
            E::LastStepMustFinish => self
                .last_step
                .map_or_else(|| self.at("$.steps".into()), |step| self.step(step, "")),
            E::MissingStepId { step }
            | E::MissingStepPrimitive { step }
            | E::MultipleStepPrimitives { step }
            | E::StepShape { step }
            | E::UnreachableStep { step } => self.step(*step, ""),
            E::MissingStepField { step, field } => self.step(
                *step,
                field.rsplit_once('.').map_or("", |(parent, _)| parent),
            ),
            E::StepFieldShape { step, field, .. } => self.step(*step, field),
            E::UnknownStepField { step, field }
            | E::UnsupportedStepControlField { step, field }
                if safe_key(field) =>
            {
                self.step(*step, field)
            }
            E::UnknownStepPrimitiveField {
                step,
                primitive,
                field,
            } if safe_key(field) => self.step(*step, &format!("{primitive}.{field}")),
            E::UnsupportedStepPrimitive { step, primitive } => self.step(*step, primitive),
            E::UnknownStepLabel { step, .. }
            | E::UnknownStepTarget { step, .. }
            | E::BackwardBranchTarget { step, .. }
            | E::BackwardEdgeNamed { from: step, .. } => self.step(*step, "then"),
            E::ConstantFault { step, .. } | E::UnsupportedConstantValue { step } => {
                self.step(*step, "set.value")
            }
            E::IdempotencyViolation { .. } => self.unique_action(),
            E::Validation(error) => self.validation(error),
            _ => self.at("$".into()),
        }
    }

    fn unique_action(&self) -> (String, DiagnosticSpan) {
        let mut actions = self
            .paths
            .iter()
            .filter(|(path, _)| path.starts_with("$.steps[") && path.ends_with(".do"));
        if let (Some((path, span)), None) = (actions.next(), actions.next()) {
            return (path.clone(), *span);
        }
        self.at("$.steps".into())
    }

    fn validation(&self, error: &vb_validate::ValidationError) -> (String, DiagnosticSpan) {
        use vb_validate::ValidationError as V;
        match error {
            V::InvalidVersion { .. } => self.at("$.version".into()),
            V::UnsupportedTrigger { .. } | V::HttpTriggerOutOfCore => self.at("$.when".into()),
            V::ActionContractMissing { .. } => self.unique_action(),
            V::LoopBodyStepOutOfRange { .. }
            | V::NodeKindConstraintViolation { .. }
            | V::InvalidThenTarget
            | V::InvalidFinish
            | V::UnreachableStep { .. }
            | V::ControlFlowCycle => self.at("$.steps".into()),
            _ => self.at("$".into()),
        }
    }

    pub(super) fn yaml(&self, error: &YamlError) -> (String, DiagnosticSpan) {
        match error {
            YamlError::DuplicateKeyAt { line, column, .. }
            | YamlError::MergeKeyForbidden { line, column } => {
                point(*line, column.saturating_add(1))
            }
            YamlError::ParseError { line, .. } => (
                "$".into(),
                self.parse_error
                    .filter(|span| span.line_start == *line)
                    .unwrap_or_else(|| DiagnosticSpan::point(*line, 1)),
            ),
            YamlError::UnknownField { field } if safe_key(field) => self.at(format!("$.{field}")),
            YamlError::FieldShape { field, .. } => self.at(format!("$.{field}")),
            YamlError::UnsupportedTrigger { .. } => self.at("$.when".into()),
            _ => self.at("$".into()),
        }
    }
}

fn safe_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 128
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn point(line: usize, column: usize) -> (String, DiagnosticSpan) {
    (String::from("$"), DiagnosticSpan::point(line, column))
}
