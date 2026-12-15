#[cfg(test)]
mod introspection_poison_regression_tests {
    use super::*;
    use crate::RuntimeError;
    use std::sync::Arc;
    use std::thread;

    fn poison_arc_mutex<T: Send + 'static>(mutex: Arc<std::sync::Mutex<T>>) {
        struct PoisonMarker;

        // RA-014 requires the guard to drop during an unwind. Check its exact
        // payload so an unrelated worker failure cannot satisfy the fixture.
        let worker_mutex = Arc::clone(&mutex);
        let handle = thread::spawn(move || {
            let Ok(_guard) = worker_mutex.lock() else {
                return;
            };
            std::panic::resume_unwind(Box::new(PoisonMarker));
        });
        assert!(matches!(handle.join(), Err(payload) if payload.is::<PoisonMarker>()));
        assert!(mutex.is_poisoned());
    }

    #[test]
    fn register_recovers_after_mutex_poison() -> proptest::test_runner::TestCaseResult {
        let mut registry = IntrospectionRegistry::new();
        poison_arc_mutex(registry.inner_arc_for_test());

        let result = registry.register(RunId::new(1));

        proptest::prop_assert!(
            result.is_ok(),
            "register must recover from mutex poison, got {result:?}"
        );
        proptest::prop_assert!(registry.is_visible(RunId::new(1)));
        Ok(())
    }

    #[test]
    fn register_with_overlap_recovers_after_mutex_poison() -> proptest::test_runner::TestCaseResult
    {
        let mut registry = IntrospectionRegistry::new();
        poison_arc_mutex(registry.inner_arc_for_test());

        let result = registry.register_with_overlap_policy(RunId::new(7));
        proptest::prop_assert!(
            result.is_ok(),
            "register_with_overlap_policy must recover, got {result:?}"
        );
        Ok(())
    }

    #[test]
    fn unregister_recovers_after_mutex_poison() -> proptest::test_runner::TestCaseResult {
        let mut registry = IntrospectionRegistry::new();
        poison_arc_mutex(registry.inner_arc_for_test());

        let result = registry.unregister(RunId::new(3));
        proptest::prop_assert!(result.is_ok(), "unregister must recover, got {result:?}");
        Ok(())
    }

    #[test]
    fn unregister_all_recovers_after_mutex_poison() -> proptest::test_runner::TestCaseResult {
        let mut registry = IntrospectionRegistry::new();
        poison_arc_mutex(registry.inner_arc_for_test());

        let result = registry.unregister_all();
        proptest::prop_assert!(
            result.is_ok(),
            "unregister_all must recover, got {result:?}"
        );
        Ok(())
    }

    #[test]
    fn admission_continues_after_poison_recovery() -> proptest::test_runner::TestCaseResult {
        let mut registry = IntrospectionRegistry::new();
        let initial = registry.register(RunId::new(100));
        proptest::prop_assert!(initial.is_ok(), "initial register must succeed");

        drop(initial);

        poison_arc_mutex(registry.inner_arc_for_test());

        let after_poison = registry.register(RunId::new(101));

        proptest::prop_assert!(
            after_poison.is_ok(),
            "post-poison register must succeed, got {after_poison:?}"
        );
        proptest::prop_assert!(registry.is_visible(RunId::new(101)));
        Ok(())
    }

    #[test]
    fn register_rejects_run_already_exists_after_poison_recovery()
    -> proptest::test_runner::TestCaseResult {
        let mut registry = IntrospectionRegistry::new();
        let first = registry.register(RunId::new(42));
        proptest::prop_assert!(first.is_ok(), "first register must succeed");

        poison_arc_mutex(registry.inner_arc_for_test());

        let dup = registry.register(RunId::new(42));

        proptest::prop_assert!(
            matches!(dup, Err(RuntimeError::RunAlreadyExists)),
            "post-recovery duplicate must surface RunAlreadyExists, got {dup:?}"
        );

        drop(first);
        Ok(())
    }
}
