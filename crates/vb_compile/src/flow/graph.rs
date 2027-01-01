//! Lower the root graph. Steps arrive in dependency order, so each step is emitted
//! once, after every step that can lead to it.
use super::builder::{Builder, Label, Tables};
use super::error::{Check, FlowError, unsupported};
use super::expr::{self, Scope, Value};
use std::collections::BTreeMap;
use vb_core::ids::SlotIdx;
use velvet_compiler::Expr;
use velvet_compiler::flow::{Accepted, Leave, Operation, Path, Step};

type Slots = BTreeMap<String, Value>;

struct Graph<'a> {
    plan: Builder,
    input: Value,
    constants: Slots,
    labels: BTreeMap<&'a str, Label>,
    /// One plan slot per slot name. Writers of one name are never on the same path.
    homes: BTreeMap<&'a str, SlotIdx>,
    /// The slots that are visible when a step starts.
    visible: BTreeMap<&'a str, Slots>,
}

/// Slot 0 of every plan holds the input.
pub(super) fn lower(flow: &Accepted) -> Check<Tables> {
    let mut plan = Builder::default();
    let input = Value::load(plan.slot()?, flow.input().clone());
    let mut labels = BTreeMap::new();
    for step in flow.steps() {
        labels.insert(step.name.as_str(), plan.label());
    }
    let mut graph = Graph {
        plan,
        input,
        constants: Slots::new(),
        labels,
        homes: BTreeMap::new(),
        visible: BTreeMap::new(),
    };
    graph.constants(flow)?;
    for step in flow.steps() {
        graph.plan.site = format!("{}.{}", flow.root(), step.name);
        graph.step(step)?;
    }
    graph.plan.tables()
}

impl<'a> Graph<'a> {
    fn constants(&mut self, flow: &Accepted) -> Check<()> {
        for (name, expr) in flow.constants() {
            self.plan.site = format!("const {name}");
            let value = self.value(expr, &Slots::new())?;
            let value = match value.ops.as_slice() {
                [_] => value,
                _ => {
                    let (slot, ty) = expr::hold(&mut self.plan, value)?;
                    Value::load(slot, ty)
                }
            };
            self.constants.insert(name.clone(), value);
        }
        Ok(())
    }

    fn value(&mut self, expr: &Expr, slots: &Slots) -> Check<Value> {
        let scope = Scope {
            input: &self.input,
            constants: &self.constants,
            slots,
        };
        expr::value(&mut self.plan, &scope, expr)
    }

    fn label(&self, step: &str) -> Check<Label> {
        let label = self.labels.get(step).copied();
        label.ok_or_else(|| FlowError::Plan(format!("no step is named `{step}`")))
    }

    fn step(&mut self, step: &'a Step) -> Check<()> {
        self.plan.place(self.label(&step.name)?)?;
        let slots = self.visible.remove(step.name.as_str()).unwrap_or_default();
        match &step.operation {
            Operation::Route(path) => self.route(path, &slots),
            Operation::Choice { arms, otherwise } => self.choice(arms, otherwise, &slots),
            Operation::Other(kind) => unsupported(&self.plan.site, format!("node kind `{kind}`")),
        }
    }

    /// Guards run in written order. The first true guard wins.
    fn choice(
        &mut self,
        arms: &'a [(Expr, Path)],
        otherwise: &'a Path,
        slots: &Slots,
    ) -> Check<()> {
        for (guard, path) in arms {
            let (yes, no) = (self.plan.label(), self.plan.label());
            let scope = Scope {
                input: &self.input,
                constants: &self.constants,
                slots,
            };
            expr::branch(&mut self.plan, &scope, guard, yes, no)?;
            self.plan.place(yes)?;
            self.route(path, slots)?;
            self.plan.place(no)?;
        }
        self.route(otherwise, slots)
    }

    /// All updates read the entry snapshot `slots`. Only the next step sees them.
    fn route(&mut self, path: &'a Path, slots: &Slots) -> Check<()> {
        let mut after = slots.clone();
        let next = match &path.leave {
            Leave::Next(step) => Some(self.label(step)?),
            Leave::Succeed(_) | Leave::Fail(..) => None,
        };
        let last = path.updates.len().checked_sub(1);
        for (index, (name, expr)) in path.updates.iter().enumerate() {
            let value = self.value(expr, slots)?;
            let home = self.home(name)?;
            let next = next.filter(|_| Some(index) == last);
            self.plan.eval(value.ops, home, next)?;
            after.insert(name.clone(), Value::load(home, value.ty));
        }
        match &path.leave {
            Leave::Next(step) => {
                if last.is_none() {
                    self.plan.jump(self.label(step)?);
                }
                self.visible.entry(step).or_insert(after);
                Ok(())
            }
            Leave::Succeed(expr) => {
                let value = self.value(expr, slots)?;
                let (result, _) = expr::hold(&mut self.plan, value)?;
                self.plan.finish(result);
                Ok(())
            }
            Leave::Fail(..) => unsupported(&self.plan.site, "exit `fail`"),
        }
    }

    fn home(&mut self, name: &'a str) -> Check<SlotIdx> {
        if let Some(slot) = self.homes.get(name) {
            return Ok(*slot);
        }
        let slot = self.plan.slot()?;
        self.homes.insert(name, slot);
        Ok(slot)
    }
}
