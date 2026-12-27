#[cfg(kani)]
mod kani_collect_verification {
    use super::*;

    // Neither helper loops or constructs a capability list. One guard
    // suffices for drop glue in unreachable EngineError variants.
    #[kani::proof]
    #[kani::unwind(1)]
    fn collect_page_pagination_bounds() {
        let raw: u32 = kani::any();
        let limit: u32 = kani::any();
        match page_size_from(raw) {
            Ok(size) => {
                assert_ne!(raw, 0);
                assert_eq!(u32::try_from(size), Ok(raw));
                assert_eq!(validate_page_bound(size, limit).is_ok(), raw <= limit);
            }
            Err(EngineError::InvalidCompiledWorkflow { .. }) => assert_eq!(raw, 0),
            Err(EngineError::CollectPageLimitExceeded) => assert!(usize::try_from(raw).is_err()),
            Err(_) => panic!("unexpected page size error"),
        }
    }

    // The bound check returns only success or a fieldless limit error.
    // No capability-list drop loop can enter its body.
    #[kani::proof]
    #[kani::unwind(1)]
    fn collect_page_bound_includes_limit() {
        let size: usize = kani::any();
        let limit: u32 = kani::any();
        let fits = usize::try_from(limit).is_ok_and(|max| size <= max);
        match validate_page_bound(size, limit) {
            Ok(()) => assert!(fits),
            Err(EngineError::CollectPageLimitExceeded) => assert!(!fits),
            Err(_) => panic!("unexpected page bound error"),
        }
    }

    // Keep the original zero-to-eight item domain. Arbitrary page sizes
    // cover empty, partial, exact and oversize requests, including usize::MAX.
    // copy_prefix visits at most eight entries and tests the guard once
    // more to exit. One arbitrary index checks every returned position.
    #[kani::proof]
    #[kani::unwind(9)]
    fn collect_prefix_preserves_order() {
        let items = [
            SlotValue::I64(0),
            SlotValue::I64(1),
            SlotValue::I64(2),
            SlotValue::I64(3),
            SlotValue::I64(4),
            SlotValue::I64(5),
            SlotValue::I64(6),
            SlotValue::I64(7),
        ];
        let count = usize::from(kani::any::<u8>() % 9);
        let size: usize = kani::any();
        let Some(input) = items.get(..count) else {
            panic!("bounded input length");
        };
        // Inspect the returned prefix throughout the proof. Destruction of
        // unrelated EngineError variants is outside this page-order property.
        let result = std::mem::ManuallyDrop::new(copy_prefix(input, size));
        let Ok(page) = &*result else {
            panic!("the bounded page must fit");
        };
        assert_eq!(page.len(), size.min(count));
        let index: usize = kani::any();
        if index < page.len() {
            assert_eq!(page.get(index), input.get(index));
        }
    }
}
