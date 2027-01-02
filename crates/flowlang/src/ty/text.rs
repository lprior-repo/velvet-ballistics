//! Private text-language boundary. The production adapter uses the pattern lane;
//! tests can substitute a `TextLanguage` without touching pattern-owned sources.
use std::collections::BTreeMap;

use crate::ast::RelOp;
use crate::diag::{Code, Finding};
use crate::pattern::{Lang, LangError as PatternLangError};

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

    /// Conservative per-length multiplicities until the pattern lane exposes
    /// longest-text enumeration. One unbounded multiplicity is a safe upper bound.
    fn byte_length_counts(&self) -> Result<Option<BTreeMap<u64, u64>>, LangError> {
        let Some((_, greatest)) = self.byte_lengths()? else {
            return Ok(None);
        };
        Ok(greatest.map(|length| BTreeMap::from([(length, u64::MAX)])))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LangError {
    Syntax,
    TooLarge,
}

impl LangError {
    fn from_pattern(error: PatternLangError) -> Self {
        match error {
            PatternLangError::Syntax => Self::Syntax,
            PatternLangError::TooLarge => Self::TooLarge,
        }
    }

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
        Ok(Self(Lang::literal(text)))
    }

    fn any() -> Self {
        Self(Lang::any())
    }

    fn parse(text: &str) -> Result<Self, LangError> {
        Lang::parse(text).map(Self).map_err(LangError::from_pattern)
    }

    fn order(op: RelOp, text: &str) -> Result<Self, LangError> {
        Ok(Self(Lang::order(op, text)))
    }

    fn byte_len(lo: u64, hi: Option<u64>) -> Result<Self, LangError> {
        Ok(Self(Lang::byte_len(lo, hi)))
    }

    fn and(&self, other: &Self) -> Result<Self, LangError> {
        self.0
            .and(&other.0)
            .map(Self)
            .map_err(LangError::from_pattern)
    }

    fn or(&self, other: &Self) -> Result<Self, LangError> {
        self.0
            .or(&other.0)
            .map(Self)
            .map_err(LangError::from_pattern)
    }

    fn not(&self) -> Result<Self, LangError> {
        self.0.not().map(Self).map_err(LangError::from_pattern)
    }

    fn is_empty(&self) -> Result<bool, LangError> {
        Ok(self.0.is_empty())
    }

    fn contains(&self, text: &str) -> Result<bool, LangError> {
        Ok(self.0.contains(text))
    }

    fn is_subset(&self, other: &Self) -> Result<bool, LangError> {
        self.0.is_subset(&other.0).map_err(LangError::from_pattern)
    }

    fn byte_lengths(&self) -> Result<Option<(u64, Option<u64>)>, LangError> {
        Ok(Some(self.0.byte_lengths()))
    }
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
            for (operator, literal) in order {
                language = language.and(&T::order(*operator, literal)?)?;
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
            Ok(Self(Lang::literal(text)))
        }
        fn any() -> Self {
            Self(Lang::any())
        }
        fn parse(text: &str) -> Result<Self, LangError> {
            Lang::parse(text).map(Self).map_err(LangError::from_pattern)
        }
        fn order(op: RelOp, text: &str) -> Result<Self, LangError> {
            Ok(Self(Lang::order(op, text)))
        }
        fn byte_len(lo: u64, hi: Option<u64>) -> Result<Self, LangError> {
            Ok(Self(Lang::byte_len(lo, hi)))
        }
        fn and(&self, other: &Self) -> Result<Self, LangError> {
            self.0
                .and(&other.0)
                .map(Self)
                .map_err(LangError::from_pattern)
        }
        fn or(&self, other: &Self) -> Result<Self, LangError> {
            self.0
                .or(&other.0)
                .map(Self)
                .map_err(LangError::from_pattern)
        }
        fn not(&self) -> Result<Self, LangError> {
            self.0.not().map(Self).map_err(LangError::from_pattern)
        }
        fn is_empty(&self) -> Result<bool, LangError> {
            Ok(self.0.is_empty())
        }
        fn contains(&self, text: &str) -> Result<bool, LangError> {
            Ok(self.0.contains(text))
        }
        fn is_subset(&self, other: &Self) -> Result<bool, LangError> {
            self.0.is_subset(&other.0).map_err(LangError::from_pattern)
        }
        fn byte_lengths(&self) -> Result<Option<(u64, Option<u64>)>, LangError> {
            Ok(Some(self.0.byte_lengths()))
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
