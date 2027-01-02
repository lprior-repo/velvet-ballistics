//! Branches for the operators that may skip an operand.
use super::{Job, Lowerer};
use crate::flow::builder::Label;
use crate::flow::error::{Check, FlowError};
use velvet_compiler::Expr;

impl<'a> Lowerer<'a, '_> {
    pub(super) fn conditional(&mut self, test: &'a Expr, yes: &'a Expr, no: &'a Expr) -> Check<()> {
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
    pub(super) fn condition(&mut self, name: &'a str, args: &'a [Expr]) -> Check<()> {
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

    pub(super) fn branch(&mut self, expr: &'a Expr, yes: Label, no: Label) {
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

    pub(super) fn chain(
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
}
