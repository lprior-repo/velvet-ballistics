use velvet_compiler::Ty;

/// Why a Flow file did not become a plan, or a value did not fit its contract.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FlowError {
    /// The checker or its host contract refused the program.
    #[error("the checker refused this workflow: {0}")]
    Refused(&'static str),
    /// The program is valid Flow, and this runtime cannot execute it yet.
    #[error("not supported by this runtime yet: {what} at {site}")]
    Unsupported { site: String, what: String },
    #[error("the lowered plan passes a runtime limit: {0}")]
    Limit(&'static str),
    #[error("the lowered plan was refused: {0}")]
    Plan(String),
    #[error("input does not match its type at {path}: {expected}")]
    Input { path: String, expected: String },
    #[error("the run returned a value outside its declared type at {0}")]
    Result(String),
}

pub(super) type Check<T> = Result<T, FlowError>;

pub(super) fn unsupported<T>(site: &str, what: impl Into<String>) -> Check<T> {
    Err(FlowError::Unsupported {
        site: site.to_owned(),
        what: what.into(),
    })
}

/// The contract's own spelling of a type, without its bounds.
pub(super) const fn type_name(ty: &Ty) -> &'static str {
    match ty {
        Ty::Int(..) => "int",
        Ty::Bool | Ty::Exact(_) => "bool",
        Ty::Float => "float",
        Ty::Unit => "unit",
        Ty::Null => "null",
        Ty::Text(..) => "text",
        Ty::Bytes(..) => "bytes",
        Ty::Instant(..) => "instant",
        Ty::Labels(_) => "labels",
        Ty::List(..) => "list",
        Ty::Record(_) => "record",
        Ty::Variant(_) => "variant",
        Ty::Tuple(_) => "tuple",
        Ty::Option(_) => "option",
        Ty::Result(..) => "result",
    }
}
