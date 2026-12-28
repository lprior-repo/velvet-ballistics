#![forbid(unsafe_code)]

mod environment;
mod evaluate;
mod helper_store;
mod helper_store_lists;
mod helper_store_values;
mod ops;
mod vm_stack;

pub use crate::lexer::{BinaryOp, UnaryOp};
pub use crate::parser::ExprHelper;
pub use crate::{ExprError, ExprResult};
pub use environment::eval_helper;
pub use evaluate::{eval_expr_program, eval_expr_program_with_store};
pub use helper_store::eval_helper_with_store;
pub use ops::{eval_binary_op, eval_unary_op};
pub use vb_core::limits::MAX_EXPRESSION_STACK;

#[cfg(test)]
mod implementation {
    // Exercise the direct implementations independently of the public imports.
    use super::environment::eval_helper;
    use super::evaluate::{eval_expr_program, eval_expr_program_with_store};
    use super::helper_store::eval_helper_with_store;
    use super::ops::{eval_binary_op, eval_unary_op};
    include!("expr_eval_tests.rs");
}

#[cfg(test)]
mod edge_tests;
#[cfg(test)]
#[path = "expr_eval/taint_tests.rs"]
mod taint_tests;
