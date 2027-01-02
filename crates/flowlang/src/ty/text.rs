//! Private text-language boundary. The production adapter uses the bounded DFA here;
//! tests can substitute a `TextLanguage` without touching the pattern lane.
use std::collections::BTreeMap;

use crate::ast::RelOp;
use crate::diag::{Code, Finding};

use super::automaton::Lang;
use super::{Len, Text};

/// The small interface used by semantic text types.
pub(crate) trait TextLanguage: Clone {
    fn literal(text: &str) -> Result<Self, LangError>;
    fn any() -> Self;
    fn parse(text: &str) -> Result<Self, LangError>;
    fn order(op: RelOp, text: &str) -> Result<Self, LangError>;
    fn byte_len(lo: u64, hi: Option<u64>) -> Result<Self, LangError>;
    fn and(&self, other: &Self) -> Result<Self, LangError>;
    fn or(&self, other: &Self) -> Result<Self, LangError>;
    fn not(&self) -> Result<Self, LangError>;
    fn is_empty(&self) -> Result<bool, LangError>;
    fn contains(&self, text: &str) -> Result<bool, LangError>;
    fn is_subset(&self, other: &Self) -> Result<bool, LangError>;
    fn byte_lengths(&self) -> Result<Option<(u64, Option<u64>)>, LangError>;
    fn byte_length_counts(&self) -> Result<Option<BTreeMap<u64, u64>>, LangError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LangError {
    Syntax,
    TooLarge,
}

impl LangError {
    pub(crate) fn finding(self, span: crate::ast::Span, rule: &str) -> Vec<Finding> {
        let code = match self {
            Self::Syntax => Code::Pattern,
            Self::TooLarge => Code::Unproved,
        };
        vec![super::finding(
            code,
            span,
            rule,
            "a bounded regular text language",
        )]
    }
}

/// Production adapter. Pattern-lane integration is isolated to this wrapper.
#[derive(Clone)]
pub(crate) struct PatternLang(Lang);

impl TextLanguage for PatternLang {
    fn literal(text: &str) -> Result<Self, LangError> {
        Lang::literal(text).map(Self).map_err(map_error)
    }

    fn any() -> Self {
        Self(Lang::any())
    }

    fn parse(text: &str) -> Result<Self, LangError> {
        Lang::parse(text).map(Self).map_err(map_error)
    }

    fn order(op: RelOp, text: &str) -> Result<Self, LangError> {
        Lang::order(op, text).map(Self).map_err(map_error)
    }

    fn byte_len(lo: u64, hi: Option<u64>) -> Result<Self, LangError> {
        Lang::byte_len(lo, hi).map(Self).map_err(map_error)
    }

    fn and(&self, other: &Self) -> Result<Self, LangError> {
        self.0.and(&other.0).map(Self).map_err(map_error)
    }

    fn or(&self, other: &Self) -> Result<Self, LangError> {
        self.0.or(&other.0).map(Self).map_err(map_error)
    }

    fn not(&self) -> Result<Self, LangError> {
        self.0.not().map(Self).map_err(map_error)
    }

    fn is_empty(&self) -> Result<bool, LangError> {
        self.0.is_empty().map_err(map_error)
    }

    fn contains(&self, text: &str) -> Result<bool, LangError> {
        self.0.contains(text).map_err(map_error)
    }

    fn is_subset(&self, other: &Self) -> Result<bool, LangError> {
        self.0.is_subset(&other.0).map_err(map_error)
    }

    fn byte_lengths(&self) -> Result<Option<(u64, Option<u64>)>, LangError> {
        self.0.byte_lengths().map_err(map_error)
    }

    fn byte_length_counts(&self) -> Result<Option<BTreeMap<u64, u64>>, LangError> {
        self.0.byte_length_counts().map_err(map_error)
    }
}

fn map_error(error: LangError) -> LangError {
    error
}

/// Compile the syntactic text representation through the private adapter.
pub(crate) fn language<T: TextLanguage>(text: &Text, len: &Len) -> Result<T, LangError> {
    let mut result = match text {
        Text::Any => T::any(),
        Text::Literal(literal) => T::literal(literal)?,
        Text::Constrained {
            matches,
            excludes,
            order,
            not_literals,
        } => {
            let mut language = T::any();
            for pattern in matches {
                language = language.and(&T::parse(pattern)?)?;
            }
            for pattern in excludes {
                language = language.and(&T::parse(pattern)?.not()?)?;
            }
            for (op, bound) in order {
                language = language.and(&T::order(*op, bound)?)?;
            }
            for literal in not_literals {
                language = language.and(&T::literal(literal)?.not()?)?;
            }
            language
        }
    };
    let mut lengths: Option<T> = None;
    for range in &len.ranges {
        let next = T::byte_len(range.lo, range.hi)?;
        lengths = Some(match lengths {
            None => next,
            Some(previous) => previous.or(&next)?,
        });
    }
    if let Some(lengths) = lengths {
        result = result.and(&lengths)?;
    } else {
        result = result.and(&T::any().not()?)?;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone)]
    struct Double(Lang);

    impl TextLanguage for Double {
        fn literal(text: &str) -> Result<Self, LangError> {
            Lang::literal(text).map(Self).map_err(map_error)
        }
        fn any() -> Self {
            Self(Lang::any())
        }
        fn parse(text: &str) -> Result<Self, LangError> {
            Lang::parse(text).map(Self).map_err(map_error)
        }
        fn order(op: RelOp, text: &str) -> Result<Self, LangError> {
            Lang::order(op, text).map(Self).map_err(map_error)
        }
        fn byte_len(lo: u64, hi: Option<u64>) -> Result<Self, LangError> {
            Lang::byte_len(lo, hi).map(Self).map_err(map_error)
        }
        fn and(&self, other: &Self) -> Result<Self, LangError> {
            self.0.and(&other.0).map(Self).map_err(map_error)
        }
        fn or(&self, other: &Self) -> Result<Self, LangError> {
            self.0.or(&other.0).map(Self).map_err(map_error)
        }
        fn not(&self) -> Result<Self, LangError> {
            self.0.not().map(Self).map_err(map_error)
        }
        fn is_empty(&self) -> Result<bool, LangError> {
            self.0.is_empty().map_err(map_error)
        }
        fn contains(&self, text: &str) -> Result<bool, LangError> {
            self.0.contains(text).map_err(map_error)
        }
        fn is_subset(&self, other: &Self) -> Result<bool, LangError> {
            self.0.is_subset(&other.0).map_err(map_error)
        }
        fn byte_lengths(&self) -> Result<Option<(u64, Option<u64>)>, LangError> {
            self.0.byte_lengths().map_err(map_error)
        }
        fn byte_length_counts(&self) -> Result<Option<BTreeMap<u64, u64>>, LangError> {
            self.0.byte_length_counts().map_err(map_error)
        }
    }

    #[test]
    fn adapter_test_double_obeys_the_same_boundary() {
        let text = Text::Constrained {
            matches: vec!["[a-z]+".to_owned()],
            excludes: vec![],
            order: vec![],
            not_literals: vec![],
        };
        let language = language::<Double>(&text, &Len::any()).unwrap();
        assert!(language.contains("abc").unwrap());
        assert!(!language.contains("123").unwrap());
    }
}
