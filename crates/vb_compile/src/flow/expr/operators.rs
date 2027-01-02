//! Operators over values that are already lowered.
use super::{Lowerer, NUMBER, Value, hold, is_bool};
use crate::flow::error::{Check, FlowError, type_name, unsupported};
use vb_core::ids::SlotIdx;
use vb_core::limits::MAX_EXPRESSION_OPS;
use vb_core::{ConstValue, ExprOp};
use velvet_compiler::{Expr, Ty};

impl Lowerer<'_, '_> {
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

    pub(super) fn apply(&mut self, name: &str, count: usize) -> Check<()> {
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

#[derive(Clone, Copy)]
pub(super) enum Rule {
    Arithmetic,
    Order,
    Equality,
}

pub(super) fn operator(name: &str) -> Option<(ExprOp, Rule)> {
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
