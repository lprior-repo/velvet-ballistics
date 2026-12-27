#![forbid(unsafe_code)]

use crate::span::{Span, SpanError};

#[cfg(kani)]
mod harnesses {
    use super::{Span, SpanError};

    #[kani::proof]
    fn kani_span_try_new_returns_ok_or_err() {
        let s: u32 = kani::any();
        let e: u32 = kani::any();

        let result = Span::try_new(s, e);

        if s <= e {
            assert!(
                result.is_ok(),
                "try_new must return Ok when start <= end: \
                 got {:?} for ({}, {})",
                result,
                s,
                e,
            );
            let Ok(span) = result else {
                panic!("ordered span rejected")
            };
            assert_eq!(span.start, s, "Ok branch must preserve start");
            assert_eq!(span.end, e, "Ok branch must preserve end");
        } else {
            assert!(
                result.is_err(),
                "try_new must return Err when start > end: \
                 got {:?} for ({}, {})",
                result,
                s,
                e,
            );
            let Err(err) = result else {
                panic!("inverted span accepted")
            };
            match err {
                SpanError::StartGreaterThanEnd { start, end } => {
                    assert_eq!(start, s, "Err must carry the original start");
                    assert_eq!(end, e, "Err must carry the original end");
                }
            }
        }
    }

    #[kani::proof]
    fn kani_span_try_new_error_carries_operands() {
        let s: u32 = kani::any();
        let e: u32 = kani::any();
        kani::assume(s > e);

        let result = Span::try_new(s, e);
        let Err(err) = result else {
            panic!("inverted span accepted")
        };

        assert_eq!(
            err,
            SpanError::StartGreaterThanEnd { start: s, end: e },
            "Err variant must carry the exact operands",
        );
    }

    #[kani::proof]
    fn kani_span_new_unchanged() {
        let s: u32 = kani::any();
        let e: u32 = kani::any();

        let span = Span::new(s, e);
        assert_eq!(span.start, s, "new must preserve start");
        assert_eq!(span.end, e, "new must preserve end");

        let literal = Span { start: s, end: e };
        assert_eq!(span, literal, "new must equal a direct struct literal");
    }

    #[kani::proof]
    fn kani_span_try_new_is_empty_consistent() {
        let s: u32 = kani::any();
        let e: u32 = kani::any();
        kani::assume(s <= e);

        let Ok(span) = Span::try_new(s, e) else {
            panic!("ordered span rejected")
        };
        assert_eq!(
            span.is_empty(),
            s == e,
            "is_empty must agree with start == end",
        );
    }
}
