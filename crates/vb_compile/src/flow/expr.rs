//! Lower one expression. Strict operators become one stack program. `&&`, `||` and the
//! conditional become branches, so an arm that is not taken is never evaluated. Records
//! and lists become construction nodes. All pending work is on an explicit stack.
use super::builder::{Builder, Label};
use super::error::{Check, FlowError, type_name, unsupported};
use std::collections::BTreeMap;
use vb_core::ids::SlotIdx;
use vb_core::limits::MAX_EXPRESSION_OPS;
use vb_core::value::FiniteF64;
use vb_core::{ConstValue, ExprOp};
use velvet_compiler::{Expr, Ty};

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

    fn conditional(&mut self, test: &'a Expr, yes: &'a Expr, no: &'a Expr) -> Check<()> {
        let slot = self.plan.slot()?;
        let (then, other, end) = (self.plan.label(), self.plan.label(), self.plan.label());
        self.schedule([
            Job::Branch(test, then, other),
            Job::Place(then),
            Job::Eval(yes),
            Job::Store(slot, end),
            Job::Place(other),
            Job::Eval(no),
            Job::Store(slot, end),
            Job::Place(end),
            Job::Load(slot),
        ]);
        Ok(())
    }

    /// `a && b` is `a ? b : false` and `a || b` is `a ? true : b`.
    fn condition(&mut self, name: &'a str, args: &'a [Expr]) -> Check<()> {
        let [left, right] = args else {
            return Err(FlowError::Plan("a condition needs two operands".into()));
        };
        let slot = self.plan.slot()?;
        let (more, known, end) = (self.plan.label(), self.plan.label(), self.plan.label());
        let and = name == "&&";
        let (yes, no) = if and { (more, known) } else { (known, more) };
        self.schedule([
            Job::Branch(left, yes, no),
            Job::Place(more),
            Job::Eval(right),
            Job::Store(slot, end),
            Job::Place(known),
            Job::Truth(!and),
            Job::Store(slot, end),
            Job::Place(end),
            Job::Load(slot),
        ]);
        Ok(())
    }

    fn branch(&mut self, expr: &'a Expr, yes: Label, no: Label) {
        let Expr::Call(name, args) = expr else {
            return self.schedule([Job::Eval(expr), Job::Test(yes, no)]);
        };
        match (name.as_str(), args.as_slice()) {
            ("!", [inner]) => self.jobs.push(Job::Branch(inner, no, yes)),
            ("&&", [left, right]) => self.chain(left, right, |more| (more, no), yes, no),
            ("||", [left, right]) => self.chain(left, right, |more| (yes, more), yes, no),
            _ => self.schedule([Job::Eval(expr), Job::Test(yes, no)]),
        }
    }

    fn chain(
        &mut self,
        left: &'a Expr,
        right: &'a Expr,
        first: impl FnOnce(Label) -> (Label, Label),
        yes: Label,
        no: Label,
    ) {
        let more = self.plan.label();
        let (holds, fails) = first(more);
        self.schedule([
            Job::Branch(left, holds, fails),
            Job::Place(more),
            Job::Branch(right, yes, no),
        ]);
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

    fn operands(&mut self, count: usize) -> Check<Vec<Value>> {
        let missing = || FlowError::Plan("an operand is missing".into());
        let base = self.values.len().checked_sub(count).ok_or_else(missing)?;
        let mut values = self.values.split_off(base);
        let total = values.iter().map(|value| value.ops.len()).sum::<usize>();
        // One more operator and the zero of a negation must still fit.
        if total > MAX_EXPRESSION_OPS.saturating_sub(2) {
            for value in &mut values {
                let (slot, ty) = hold(self.plan, value.clone())?;
                *value = Value::load(slot, ty);
            }
        }
        Ok(values)
    }

    fn apply(&mut self, name: &str, count: usize) -> Check<()> {
        let values = self.operands(count)?;
        let result = match values.as_slice() {
            _ if name == "[]" => self.list(values)?,
            _ if name.starts_with('{') => self.record(name, values)?,
            [value] => self.unary(name, value)?,
            [left, right] => self.binary(name, left, right)?,
            _ => return unsupported(&self.plan.site, format!("intrinsic `{name}`")),
        };
        self.values.push(result);
        Ok(())
    }

    fn unary(&mut self, name: &str, value: &Value) -> Check<Value> {
        let (first, last, ty) = match (name, &value.ty) {
            ("!", ty) if is_bool(ty) => (None, ExprOp::Not, Ty::Bool),
            ("len", Ty::List(..)) => (None, ExprOp::Length, NUMBER),
            ("neg", Ty::Int(..)) => (Some(ConstValue::I64(0)), ExprOp::Sub, NUMBER),
            (_, ty) => return self.mismatch(name, ty),
        };
        let mut ops = Vec::new();
        if let Some(constant) = first {
            ops.push(self.plan.constant(constant)?);
        }
        ops.extend(&value.ops);
        ops.push(last);
        Ok(Value { ops, ty })
    }

    fn binary(&mut self, name: &str, left: &Value, right: &Value) -> Check<Value> {
        let Some((op, rule)) = operator(name) else {
            return unsupported(&self.plan.site, format!("intrinsic `{name}`"));
        };
        let ty = match (rule, &left.ty) {
            (Rule::Arithmetic, Ty::Int(..)) => NUMBER,
            (Rule::Order, Ty::Int(..) | Ty::Float) => Ty::Bool,
            (Rule::Equality, ty) if is_scalar(ty) => Ty::Bool,
            (_, ty) => return self.mismatch(name, ty),
        };
        let mut ops = left.ops.clone();
        ops.extend(&right.ops);
        ops.push(op);
        Ok(Value { ops, ty })
    }

    fn mismatch<T>(&self, name: &str, ty: &Ty) -> Check<T> {
        let what = format!("operator `{name}` on {}", type_name(ty));
        unsupported(&self.plan.site, what)
    }

    fn slots(&self, values: &[Value]) -> Check<Vec<SlotIdx>> {
        values
            .iter()
            .map(|value| match value.ops.as_slice() {
                [ExprOp::LoadSlot(slot)] => Ok(*slot),
                _ => Err(FlowError::Plan("a member has no slot".into())),
            })
            .collect()
    }

    fn list(&mut self, values: Vec<Value>) -> Check<Value> {
        let slots = self.slots(&values)?;
        let item = values.into_iter().next().map_or(Ty::Null, |value| value.ty);
        let output = self.plan.slot()?;
        self.plan.list(slots, output);
        Ok(Value::load(output, Ty::List(0, 0, Box::new(item))))
    }

    fn record(&mut self, name: &str, values: Vec<Value>) -> Check<Value> {
        let slots = self.slots(&values)?;
        let names = Expr::record_fields(name).unwrap_or_default();
        let mut fields = Vec::with_capacity(slots.len());
        for (name, slot) in names.iter().zip(slots) {
            fields.push((self.plan.symbol(name)?, slot));
        }
        let output = self.plan.slot()?;
        self.plan.object(fields, output);
        let types = values.into_iter().map(|value| value.ty);
        let types = names.into_iter().map(str::to_owned).zip(types).collect();
        Ok(Value::load(output, Ty::Record(types)))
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

#[derive(Clone, Copy)]
enum Rule {
    Arithmetic,
    Order,
    Equality,
}

fn operator(name: &str) -> Option<(ExprOp, Rule)> {
    Some(match name {
        "+" => (ExprOp::Add, Rule::Arithmetic),
        "-" => (ExprOp::Sub, Rule::Arithmetic),
        "*" => (ExprOp::Mul, Rule::Arithmetic),
        "/" => (ExprOp::EuclidDiv, Rule::Arithmetic),
        "%" => (ExprOp::EuclidRem, Rule::Arithmetic),
        "<" => (ExprOp::Lt, Rule::Order),
        "<=" => (ExprOp::Lte, Rule::Order),
        ">" => (ExprOp::Gt, Rule::Order),
        ">=" => (ExprOp::Gte, Rule::Order),
        "==" => (ExprOp::Eq, Rule::Equality),
        "!=" => (ExprOp::NotEq, Rule::Equality),
        _ => return None,
    })
}

/// Kinds whose stored value is equal exactly when the Flow values are equal. Every
/// text of a run is stored once. Equal records and lists can be stored twice.
const fn is_scalar(ty: &Ty) -> bool {
    match ty {
        Ty::Int(..)
        | Ty::Bool
        | Ty::Exact(_)
        | Ty::Float
        | Ty::Unit
        | Ty::Null
        | Ty::Text(..)
        | Ty::Labels(_) => true,
        Ty::Bytes(..)
        | Ty::Instant(..)
        | Ty::List(..)
        | Ty::Record(_)
        | Ty::Variant(_)
        | Ty::Tuple(_)
        | Ty::Option(_)
        | Ty::Result(..) => false,
    }
}
