//! Plan nodes with symbolic targets. Every label is placed after the nodes that
//! name it, so the finished plan only has forward edges.
use super::error::{Check, FlowError};
use crate::source_symbols::{SourceSymbolError, SourceSymbolTable};
use vb_core::ids::{AccessorIdx, ConstIdx, ExprIdx, SlotIdx, StepIdx, SymbolId};
use vb_core::workflow::{
    AccessorProgram, CompiledNode, CompiledNodeKind, ErrorRouting, ExprBranch, ExprOp, ExprProgram,
    NodeRouting, PathSegment,
};
use vb_core::{ConstValue, limits};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Label(usize);

enum Draft {
    Eval(ExprIdx),
    Object(Box<[(SymbolId, SlotIdx)]>),
    List(Box<[SlotIdx]>),
    Choose {
        test: ExprIdx,
        yes: Label,
        no: Label,
    },
    Jump(Label),
    Finish(SlotIdx),
}

struct Entry {
    draft: Draft,
    output: Option<SlotIdx>,
    /// Without a label, control falls through to the following node.
    next: Option<Label>,
}

#[derive(Default)]
pub(super) struct Builder {
    entries: Vec<Entry>,
    names: Vec<Box<str>>,
    places: Vec<Option<StepIdx>>,
    expressions: Vec<ExprProgram>,
    accessors: Vec<AccessorProgram>,
    constants: Vec<ConstValue>,
    symbols: SourceSymbolTable,
    slots: u16,
    /// The Flow node that the next entries belong to.
    pub(super) site: String,
}

/// The tables of a finished plan.
pub(super) struct Tables {
    pub(super) nodes: Box<[CompiledNode]>,
    pub(super) names: Box<[Box<str>]>,
    pub(super) expressions: Box<[ExprProgram]>,
    pub(super) accessors: Box<[AccessorProgram]>,
    pub(super) constants: Box<[ConstValue]>,
    pub(super) symbols: Box<[Box<str>]>,
    pub(super) slots: u16,
    /// Nodes that add one value to the store of a run.
    pub(super) builds: u64,
}

fn limit(what: &'static str) -> FlowError {
    FlowError::Limit(what)
}

/// The position of an equal entry, or of a new one.
fn intern<T: PartialEq>(table: &mut Vec<T>, value: T, max: usize) -> Check<u16> {
    let found = table.iter().position(|held| *held == value);
    let index = found.unwrap_or(table.len());
    if index >= max {
        return Err(limit("constants, accessors or expressions"));
    }
    if found.is_none() {
        table.push(value);
    }
    u16::try_from(index).map_err(|_| limit("table index"))
}

impl Builder {
    pub(super) fn slot(&mut self) -> Check<SlotIdx> {
        let slot = SlotIdx::new(self.slots);
        self.slots = self.slots.checked_add(1).ok_or(limit("slots"))?;
        Ok(slot)
    }

    pub(super) fn label(&mut self) -> Label {
        self.places.push(None);
        Label(self.places.len().saturating_sub(1))
    }

    /// Make a label name the next node.
    pub(super) fn place(&mut self, label: Label) -> Check<()> {
        let step = self.step(self.entries.len())?;
        let place = self.places.get_mut(label.0).ok_or(limit("labels"))?;
        if place.replace(step).is_some() {
            return Err(FlowError::Plan("a label names two nodes".into()));
        }
        Ok(())
    }

    fn step(&self, index: usize) -> Check<StepIdx> {
        u16::try_from(index)
            .map(StepIdx::new)
            .map_err(|_| limit("steps"))
    }

    pub(super) fn symbol(&mut self, text: &str) -> Check<SymbolId> {
        self.symbols.intern(text).map_err(|error| match error {
            SourceSymbolError::SymbolTooLong { .. } => limit("bytes in one text"),
            other => FlowError::Plan(other.to_string()),
        })
    }

    pub(super) fn constant(&mut self, value: ConstValue) -> Check<ExprOp> {
        let index = intern(&mut self.constants, value, limits::MAX_CONSTANTS)?;
        Ok(ExprOp::LoadConst(ConstIdx::new(index)))
    }

    pub(super) fn field(&mut self, root: SlotIdx, names: &[&str]) -> Check<ExprOp> {
        if names.is_empty() {
            return Ok(ExprOp::LoadSlot(root));
        }
        let mut path = Vec::with_capacity(names.len());
        for name in names {
            path.push(PathSegment::Field(self.symbol(name)?));
        }
        let program = AccessorProgram {
            root,
            path: path.into_boxed_slice(),
        };
        let index = intern(&mut self.accessors, program, limits::MAX_ACCESSORS)?;
        Ok(ExprOp::LoadAccessor(AccessorIdx::new(index)))
    }

    fn program(&mut self, ops: Vec<ExprOp>) -> Check<ExprIdx> {
        let program = ExprProgram::try_from_ops(ops.into_boxed_slice())
            .map_err(|error| FlowError::Plan(error.to_string()))?;
        let index = intern(&mut self.expressions, program, limits::MAX_EXPRESSIONS)?;
        Ok(ExprIdx::new(index))
    }

    fn push(&mut self, draft: Draft, output: Option<SlotIdx>, next: Option<Label>) {
        self.names.push(self.site.as_str().into());
        self.entries.push(Entry {
            draft,
            output,
            next,
        });
    }

    /// Write the value of `ops` to `output`, then go to `next` or the following node.
    pub(super) fn eval(
        &mut self,
        ops: Vec<ExprOp>,
        output: SlotIdx,
        next: Option<Label>,
    ) -> Check<()> {
        let program = self.program(ops)?;
        self.push(Draft::Eval(program), Some(output), next);
        Ok(())
    }

    pub(super) fn object(&mut self, fields: Vec<(SymbolId, SlotIdx)>, output: SlotIdx) {
        self.push(Draft::Object(fields.into_boxed_slice()), Some(output), None);
    }

    pub(super) fn list(&mut self, items: Vec<SlotIdx>, output: SlotIdx) {
        self.push(Draft::List(items.into_boxed_slice()), Some(output), None);
    }

    pub(super) fn choose(&mut self, ops: Vec<ExprOp>, yes: Label, no: Label) -> Check<()> {
        let test = self.program(ops)?;
        self.push(Draft::Choose { test, yes, no }, None, None);
        Ok(())
    }

    pub(super) fn jump(&mut self, to: Label) {
        self.push(Draft::Jump(to), None, None);
    }

    pub(super) fn finish(&mut self, result: SlotIdx) {
        self.push(Draft::Finish(result), None, None);
    }

    fn target(&self, label: Label) -> Check<StepIdx> {
        let place = self.places.get(label.0).copied().flatten();
        place.ok_or_else(|| FlowError::Plan("a label names no node".into()))
    }

    fn node(&self, index: usize, entry: &Entry) -> Check<CompiledNode> {
        let after = match entry.next {
            Some(label) => self.target(label)?,
            None => self.step(index.saturating_add(1))?,
        };
        let (kind, next) = match &entry.draft {
            Draft::Eval(expr) => (CompiledNodeKind::EvalExpr { expr: *expr }, Some(after)),
            Draft::Object(fields) => {
                let fields = fields.clone();
                (CompiledNodeKind::BuildObject { fields }, Some(after))
            }
            Draft::List(items) => {
                let items = items.clone();
                (CompiledNodeKind::BuildList { items }, Some(after))
            }
            Draft::Choose { test, yes, no } => (self.branch(*test, *yes, *no)?, None),
            Draft::Jump(to) => {
                let target = self.target(*to)?;
                (CompiledNodeKind::Jump { target }, None)
            }
            Draft::Finish(result) => (CompiledNodeKind::Finish { result: *result }, None),
        };
        Ok(CompiledNode {
            id: self.step(index)?,
            output: entry.output.into(),
            routing: NodeRouting {
                next: next.into(),
                error: ErrorRouting::None,
            },
            kind,
            retry: None,
        })
    }

    fn branch(&self, condition: ExprIdx, yes: Label, no: Label) -> Check<CompiledNodeKind> {
        let target = self.target(yes)?;
        Ok(CompiledNodeKind::Choose {
            branches: Box::from([ExprBranch { condition, target }]),
            otherwise: Some(self.target(no)?).into(),
        })
    }

    pub(super) fn tables(self) -> Check<Tables> {
        let nodes = self
            .entries
            .iter()
            .enumerate()
            .map(|(index, entry)| self.node(index, entry))
            .collect::<Check<Box<[_]>>>()?;
        let builds = nodes.iter().filter(|node| stores_value(&node.kind)).count();
        let symbols = self
            .symbols
            .finish()
            .map_err(|error| FlowError::Plan(error.to_string()))?;
        Ok(Tables {
            nodes,
            names: self.names.into_boxed_slice(),
            expressions: self.expressions.into_boxed_slice(),
            accessors: self.accessors.into_boxed_slice(),
            constants: self.constants.into_boxed_slice(),
            symbols,
            slots: self.slots,
            builds: u64::try_from(builds).map_err(|_| limit("steps"))?,
        })
    }
}

const fn stores_value(kind: &CompiledNodeKind) -> bool {
    matches!(
        kind,
        CompiledNodeKind::BuildObject { .. } | CompiledNodeKind::BuildList { .. }
    )
}
