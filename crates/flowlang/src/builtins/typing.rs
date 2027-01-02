//! Static result types for built-in calls.

use crate::diag::Code;
use crate::ty::{Ty, Types};
use crate::value::Value;

use super::signature;

/// One argument's static type and, when known, its literal value.
pub(crate) struct Arg<'a> {
    pub ty: &'a Ty,
    pub literal: Option<&'a Value>,
}

/// Infer the result type of a built-in call from its operands and expected type.
pub(crate) fn result_type(
    name: &str,
    types: &[Ty],
    args: &[Arg<'_>],
    want: Option<&Ty>,
    decls: &Types,
) -> Result<Ty, Code> {
    if signature(name).is_none() {
        return Err(Code::Unknown);
    }
    let _ = (types, args, want, decls);
    Err(Code::Type)
}
