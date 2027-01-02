//! Lower one expression. Strict operators become one stack program. `&&`, `||` and the
//! conditional become branches, so an arm that is not taken is never evaluated. Records
//! and lists become construction nodes. All pending work is on an explicit stack.
use super::builder::{Builder, Label};
use super::error::{Check, FlowError, unsupported};
use std::collections::BTreeMap;
use vb_core::ids::SlotIdx;
use vb_core::value::FiniteF64;
use vb_core::{ConstValue, ExprOp};
use velvet_compiler::{Expr, Ty};

mod lazy;
mod operators;
use operators::operator;

const NUMBER: Ty = Ty::Int(i64::MIN, i64::MAX);

/// A pending program. It only reads slots that no later node can write.
#[derive(Debug, Clone)]
pub(super) struct Value {
    pub(super) ops: Vec<ExprOp>,
    /// Only the kind is exact. The checker has already proved the bounds.
    pub(super) ty: Ty,
}

impl Value {
    pub(super) fn load(slot: SlotIdx, ty: Ty) -> Self {
        Self {
            ops: vec![ExprOp::LoadSlot(slot)],
            ty,
        }
    }

    /// Reading a slot or a constant cannot fault, so its order does not matter.
    fn is_load(&self) -> bool {
        matches!(
            self.ops.as_slice(),
            [ExprOp::LoadSlot(_) | ExprOp::LoadConst(_)]
        )
    }
}

/// The names that an expression may read.
pub(super) struct Scope<'a> {
    pub(super) input: &'a Value,
    pub(super) constants: &'a BTreeMap<String, Value>,
    pub(super) slots: &'a BTreeMap<String, Value>,
}

enum Job<'a> {
    Eval(&'a Expr),
    /// Keep evaluation order: finish the value on top before later nodes run.
    Settle,
    /// Move the value on top into a slot.
    Hold,
    Apply(&'a str, usize),
    Branch(&'a Expr, Label, Label),
    Test(Label, Label),
    Place(Label),
    Store(SlotIdx, Label),
    Load(SlotIdx),
    Truth(bool),
}

struct Lowerer<'a, 'b> {
    plan: &'b mut Builder,
    scope: &'b Scope<'b>,
    jobs: Vec<Job<'a>>,
    values: Vec<Value>,
    stored: BTreeMap<u16, Ty>,
}

/// Emit what `expr` needs and return the program that reads its value.
pub(super) fn value(plan: &mut Builder, scope: &Scope<'_>, expr: &Expr) -> Check<Value> {
    let mut lowerer = Lowerer::new(plan, scope, Job::Eval(expr));
    lowerer.run()?;
    lowerer.pop()
}

/// Emit a test of `expr`. Control continues at one of the two labels.
pub(super) fn branch(
    plan: &mut Builder,
    scope: &Scope<'_>,
    expr: &Expr,
    yes: Label,
    no: Label,
) -> Check<()> {
    Lowerer::new(plan, scope, Job::Branch(expr, yes, no)).run()
}

/// Whether lowering `expr` emits nodes, and not only a stack program.
fn emits_nodes(expr: &Expr) -> bool {
    let mut pending = vec![expr];
    while let Some(expr) = pending.pop() {
        match expr {
            Expr::List(_) => return true,
            Expr::Call(name, args) => {
                if is_lazy(name) || name.starts_with('{') {
                    return true;
                }
                pending.extend(args);
            }
            _ => {}
        }
    }
    false
}

fn is_lazy(name: &str) -> bool {
    matches!(name, "&&" | "||" | "ifelse")
}

const fn is_bool(ty: &Ty) -> bool {
    matches!(ty, Ty::Bool | Ty::Exact(_))
}

impl<'a, 'b> Lowerer<'a, 'b> {
    fn new(plan: &'b mut Builder, scope: &'b Scope<'b>, job: Job<'a>) -> Self {
        Self {
            plan,
            scope,
            jobs: vec![job],
            values: Vec::new(),
            stored: BTreeMap::new(),
        }
    }

    fn run(&mut self) -> Check<()> {
        while let Some(job) = self.jobs.pop() {
            match job {
                Job::Eval(expr) => self.eval(expr)?,
                Job::Settle => self.settle()?,
                Job::Hold => {
                    self.hold()?;
                }
                Job::Apply(name, count) => self.apply(name, count)?,
                Job::Branch(expr, yes, no) => self.branch(expr, yes, no),
                Job::Test(yes, no) => {
                    let value = self.pop()?;
                    self.plan.choose(value.ops, yes, no)?;
                }
                Job::Place(label) => self.plan.place(label)?,
                Job::Store(slot, next) => self.store(slot, next)?,
                Job::Load(slot) => self.reload(slot)?,
                Job::Truth(truth) => self.literal(ConstValue::Bool(truth), Ty::Bool)?,
            }
        }
        Ok(())
    }

    fn pop(&mut self) -> Check<Value> {
        let empty = || FlowError::Plan("an operand is missing".into());
        self.values.pop().ok_or_else(empty)
    }

    /// Run `steps` in written order before the work that is already pending.
    fn schedule<const N: usize>(&mut self, steps: [Job<'a>; N]) {
        self.jobs.extend(steps.into_iter().rev());
    }

    fn literal(&mut self, value: ConstValue, ty: Ty) -> Check<()> {
        let ops = vec![self.plan.constant(value)?];
        self.values.push(Value { ops, ty });
        Ok(())
    }

    fn eval(&mut self, expr: &'a Expr) -> Check<()> {
        match expr {
            Expr::Int(number) => self.literal(ConstValue::I64(*number), NUMBER),
            Expr::Bool(truth) => self.literal(ConstValue::Bool(*truth), Ty::Bool),
            Expr::Unit => self.literal(ConstValue::Null, Ty::Unit),
            Expr::Null => self.literal(ConstValue::Null, Ty::Null),
            Expr::Float(raw) => {
                let number = raw.parse().ok().and_then(|n| FiniteF64::new(n).ok());
                let number = number.ok_or(FlowError::Limit("float literal"))?;
                self.literal(ConstValue::F64(number), Ty::Float)
            }
            Expr::Text(text) => {
                let symbol = self.plan.symbol(text)?;
                self.literal(ConstValue::Symbol(symbol), Ty::Text(0, i64::MAX))
            }
            Expr::Path(path) => self.path(path),
            Expr::List(items) => {
                self.collect("[]", items);
                Ok(())
            }
            Expr::Call(name, args) => self.call(name, args),
        }
    }

    fn call(&mut self, name: &'a str, args: &'a [Expr]) -> Check<()> {
        match (name, args) {
            ("&&" | "||", [_, _]) => self.condition(name, args),
            ("ifelse", [test, yes, no]) => self.conditional(test, yes, no),
            _ if name.starts_with('{') => {
                self.collect(name, args);
                Ok(())
            }
            ("neg" | "!" | "len", [arg]) => {
                self.schedule([Job::Eval(arg), Job::Apply(name, 1)]);
                Ok(())
            }
            (_, [left, right]) if operator(name).is_some() => {
                self.jobs.extend([Job::Apply(name, 2), Job::Eval(right)]);
                if emits_nodes(right) {
                    self.jobs.push(Job::Settle);
                }
                self.jobs.push(Job::Eval(left));
                Ok(())
            }
            _ => unsupported(&self.plan.site, format!("intrinsic `{name}`")),
        }
    }

    /// Each member settles in its own slot, from left to right.
    fn collect(&mut self, name: &'a str, members: &'a [Expr]) {
        self.jobs.push(Job::Apply(name, members.len()));
        for member in members.iter().rev() {
            self.jobs.extend([Job::Hold, Job::Eval(member)]);
        }
    }

    fn settle(&mut self) -> Check<()> {
        match self.values.last() {
            Some(value) if !value.is_load() => self.hold().map(|_| ()),
            _ => Ok(()),
        }
    }

    fn hold(&mut self) -> Check<SlotIdx> {
        let value = self.pop()?;
        let (slot, ty) = hold(self.plan, value)?;
        self.values.push(Value::load(slot, ty));
        Ok(slot)
    }

    fn store(&mut self, slot: SlotIdx, next: Label) -> Check<()> {
        let value = self.pop()?;
        self.plan.eval(value.ops, slot, Some(next))?;
        self.stored.entry(slot.get()).or_insert(value.ty);
        Ok(())
    }

    fn reload(&mut self, slot: SlotIdx) -> Check<()> {
        let missing = || FlowError::Plan("a branch result is missing".into());
        let ty = self.stored.remove(&slot.get()).ok_or_else(missing)?;
        self.values.push(Value::load(slot, ty));
        Ok(())
    }

    fn path(&mut self, path: &str) -> Check<()> {
        let mut names = path.split('.');
        let root = names.next().unwrap_or_default();
        let held = match root {
            "in" => Some(self.scope.input),
            "v" => names.next().and_then(|name| self.scope.slots.get(name)),
            "c" => names.next().and_then(|name| self.scope.constants.get(name)),
            _ => return unsupported(&self.plan.site, format!("name `{path}`")),
        };
        let held = held.ok_or_else(|| FlowError::Plan(format!("`{path}` has no slot")))?;
        let fields: Vec<_> = names.collect();
        let mut ty = &held.ty;
        for name in &fields {
            ty = ty.field(name).map_err(FlowError::Refused)?;
        }
        let ops = match held.ops.as_slice() {
            [ExprOp::LoadSlot(slot)] => vec![self.plan.field(*slot, &fields)?],
            _ => held.ops.clone(),
        };
        self.values.push(Value {
            ops,
            ty: ty.clone(),
        });
        Ok(())
    }
}

/// Give a value a slot of its own, unless it already is one.
pub(super) fn hold(plan: &mut Builder, value: Value) -> Check<(SlotIdx, Ty)> {
    if let [ExprOp::LoadSlot(slot)] = value.ops.as_slice() {
        return Ok((*slot, value.ty));
    }
    let slot = plan.slot()?;
    plan.eval(value.ops, slot, None)?;
    Ok((slot, value.ty))
}
