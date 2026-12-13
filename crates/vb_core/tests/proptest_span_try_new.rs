#![forbid(unsafe_code)]

use proptest::prelude::*;
use vb_core::span::{Span, SpanError};

fn span_pair() -> impl Strategy<Value = (u32, u32)> {
    (any::<u32>(), any::<u32>())
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 1024,
        .. ProptestConfig::default()
    })]

    #[test]
    fn try_new_is_total((s, e) in span_pair()) {
        let result = Span::try_new(s, e);
        if s <= e {
            let Ok(span) = result else {
                return Err(TestCaseError::fail("try_new must accept start <= end"));
            };
            prop_assert_eq!(span.start, s);
            prop_assert_eq!(span.end, e);
        } else {
            let Err(err) = result else {
                return Err(TestCaseError::fail("try_new must reject start > end"));
            };
            prop_assert_eq!(
                err,
                SpanError::StartGreaterThanEnd { start: s, end: e }
            );
        }
    }

    #[test]
    fn new_is_unchanged((s, e) in span_pair()) {
        let span = Span::new(s, e);
        prop_assert_eq!(span.start, s);
        prop_assert_eq!(span.end, e);
    }

    #[test]
    fn try_new_error_carries_operands((s, e) in (any::<u32>(), any::<u32>()).prop_filter(
        "inverted pair",
        |(s, e)| s > e,
    )) {
        let Err(err) = Span::try_new(s, e) else {
            return Err(TestCaseError::fail("inverted pair must be Err"));
        };
        match err {
            SpanError::StartGreaterThanEnd { start, end } => {
                prop_assert_eq!(start, s);
                prop_assert_eq!(end, e);
            }
            _ => prop_assert!(false, "unexpected SpanError variant: {:?}", err),
        }
    }

    #[test]
    fn try_new_is_empty_matches_offsets((s, e) in span_pair()) {
        if let Ok(span) = Span::try_new(s, e) {
            prop_assert_eq!(span.is_empty(), s == e);
        }
    }

    #[test]
    fn try_new_zero_zero_is_span_zero(_unused in 0u8..1) {
        let Ok(span) = Span::try_new(0, 0) else {
            return Err(TestCaseError::fail("0,0 must be Ok"));
        };
        prop_assert_eq!(span, Span::ZERO);
        prop_assert!(span.is_empty());
    }

    #[test]
    fn try_new_max_max_is_empty(_unused in 0u8..1) {
        let Ok(span) = Span::try_new(u32::MAX, u32::MAX) else {
            return Err(TestCaseError::fail("MAX,MAX must be Ok"));
        };
        prop_assert_eq!(span.start, u32::MAX);
        prop_assert_eq!(span.end, u32::MAX);
        prop_assert!(span.is_empty());
    }

    #[test]
    fn try_new_max_zero_is_err(_unused in 0u8..1) {
        let Err(err) = Span::try_new(u32::MAX, 0) else {
            return Err(TestCaseError::fail("MAX,0 must be Err"));
        };
        prop_assert_eq!(
            err,
            SpanError::StartGreaterThanEnd { start: u32::MAX, end: 0 }
        );
    }
}
