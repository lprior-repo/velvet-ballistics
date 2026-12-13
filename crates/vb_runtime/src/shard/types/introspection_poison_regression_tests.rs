#[cfg(test)]
mod introspection_poison_regression_tests {
    use super::*;
    use crate::RuntimeError;
    use std::panic::AssertUnwindSafe;
    use std::sync::Arc;
    use std::thread;

    fn poison_arc_mutex<T: Send + 'static>(mutex: Arc<std::sync::Mutex<T>>) {
        let handle = thread::spawn(move || {
            let _guard = mutex.lock().expect("acquire lock to poison");
            panic!("intentional poison for RA-014 regression test");
        });
        let result = std::panic::catch_unwind(AssertUnwindSafe(move || {
            let _ = handle.join();
        }));
        let _ = result;
    }

    #[test]
    fn register_recovers_after_mutex_poison() {
        let mut registry = IntrospectionRegistry::new();
        poison_arc_mutex(registry.inner_arc_for_test());

        let result = registry.register(RunId::new(1));

        assert!(
            result.is_ok(),
            "register must recover from mutex poison, got {result:?}"
        );
        assert!(registry.is_visible(RunId::new(1)));
    }

    #[test]
    fn register_with_overlap_recovers_after_mutex_poison() {
        let mut registry = IntrospectionRegistry::new();
        poison_arc_mutex(registry.inner_arc_for_test());

        let result = registry.register_with_overlap_policy(RunId::new(7));
        assert!(
            result.is_ok(),
            "register_with_overlap_policy must recover, got {result:?}"
        );
    }

    #[test]
    fn unregister_recovers_after_mutex_poison() {
        let mut registry = IntrospectionRegistry::new();
        poison_arc_mutex(registry.inner_arc_for_test());

        let result = registry.unregister(RunId::new(3));
        assert!(result.is_ok(), "unregister must recover, got {result:?}");
    }

    #[test]
    fn unregister_all_recovers_after_mutex_poison() {
        let mut registry = IntrospectionRegistry::new();
        poison_arc_mutex(registry.inner_arc_for_test());

        let result = registry.unregister_all();
        assert!(
            result.is_ok(),
            "unregister_all must recover, got {result:?}"
        );
    }

    #[test]
    fn admission_continues_after_poison_recovery() {
        let mut registry = IntrospectionRegistry::new();
        let initial = registry.register(RunId::new(100));
        assert!(initial.is_ok(), "initial register must succeed");

        drop(initial);

        poison_arc_mutex(registry.inner_arc_for_test());

        let after_poison = registry.register(RunId::new(101));

        assert!(
            after_poison.is_ok(),
            "post-poison register must succeed, got {after_poison:?}"
        );
        assert!(registry.is_visible(RunId::new(101)));
    }

    #[test]
    fn register_rejects_run_already_exists_after_poison_recovery() {
        let mut registry = IntrospectionRegistry::new();
        let first = registry.register(RunId::new(42));
        assert!(first.is_ok(), "first register must succeed");

        poison_arc_mutex(registry.inner_arc_for_test());

        let dup = registry.register(RunId::new(42));

        assert!(
            matches!(dup, Err(RuntimeError::RunAlreadyExists)),
            "post-recovery duplicate must surface RunAlreadyExists, got {dup:?}"
        );

        drop(first);
    }
}
