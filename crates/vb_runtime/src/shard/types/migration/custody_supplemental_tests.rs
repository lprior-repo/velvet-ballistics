#[cfg(test)]
mod custody_supplemental_tests {
    use super::{MigrationCustody, StageCreateError, TransferProgress};
    use std::cell::Cell;
    use std::rc::Rc;

    struct DropCounter {
        identity: Box<u32>,
        drops: Rc<Cell<usize>>,
    }

    impl DropCounter {
        fn new(id: u32, drops: &Rc<Cell<usize>>) -> Self {
            Self {
                identity: Box::new(id),
                drops: Rc::clone(drops),
            }
        }

        fn identity(&self) -> *const u32 {
            self.identity.as_ref() as *const u32
        }
    }

    impl Drop for DropCounter {
        fn drop(&mut self) {
            self.drops.set(self.drops.get() + 1);
        }
    }

    #[test]
    fn invalid_capacity_is_rejected_before_staging() {
        for (limit, maximum) in [(0, 0), (0, 1), (2, 1), (1, 0)] {
            assert!(matches!(
                MigrationCustody::<u32>::try_new(limit, maximum),
                Err(StageCreateError::InvalidCapacity)
            ));
        }
    }

    #[test]
    fn full_restore_returns_same_owned_value() -> proptest::test_runner::TestCaseResult {
        let first_drops = Rc::new(Cell::new(0));
        let second_drops = Rc::new(Cell::new(0));
        let mut stage = MigrationCustody::try_new(1, 1)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        let first = DropCounter::new(11, &first_drops);
        let first_identity = first.identity();
        proptest::prop_assert_eq!(
            stage.push_back(first).map_err(|item| *item.identity),
            Ok(())
        );
        let second = DropCounter::new(22, &second_drops);
        let second_identity = second.identity();
        let returned = stage.restore_front(second).err();
        proptest::prop_assert_eq!(
            returned.as_ref().map(DropCounter::identity),
            Some(second_identity)
        );
        proptest::prop_assert_eq!(
            stage
                .entries()
                .map(DropCounter::identity)
                .collect::<Vec<_>>(),
            vec![first_identity]
        );
        proptest::prop_assert_eq!(stage.len(), 1);
        proptest::prop_assert_eq!(first_drops.get(), 0);
        proptest::prop_assert_eq!(second_drops.get(), 0);
        drop(returned);
        proptest::prop_assert_eq!(second_drops.get(), 1);
        proptest::prop_assert_eq!(first_drops.get(), 0);
        drop(stage);
        proptest::prop_assert_eq!(first_drops.get(), 1);
        Ok(())
    }

    #[test]
    fn repeated_refusal_preserves_identity_and_drops_only_on_owner_release()
    -> proptest::test_runner::TestCaseResult {
        let first_drops = Rc::new(Cell::new(0));
        let second_drops = Rc::new(Cell::new(0));
        let extra_drops = Rc::new(Cell::new(0));
        let first = DropCounter::new(11, &first_drops);
        let second = DropCounter::new(22, &second_drops);
        let first_identity = first.identity();
        let second_identity = second.identity();
        let mut stage = MigrationCustody::try_new(3, 3)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        proptest::prop_assert_eq!(
            stage.push_back(first).map_err(|item| *item.identity),
            Ok(())
        );
        proptest::prop_assert_eq!(
            stage.push_back(second).map_err(|item| *item.identity),
            Ok(())
        );
        for _ in 0..3 {
            proptest::prop_assert_eq!(stage.transfer_front(Err), TransferProgress::Refused);
            proptest::prop_assert_eq!(
                stage.in_flight().map(DropCounter::identity),
                Some(first_identity)
            );
            proptest::prop_assert_eq!(
                stage
                    .entries()
                    .map(DropCounter::identity)
                    .collect::<Vec<_>>(),
                vec![first_identity, second_identity]
            );
            proptest::prop_assert_eq!(stage.len(), 2);
            proptest::prop_assert_eq!(first_drops.get(), 0);
            proptest::prop_assert_eq!(second_drops.get(), 0);
        }
        let extra = DropCounter::new(33, &extra_drops);
        let extra_identity = extra.identity();
        let returned = stage.push_back(extra).err();
        proptest::prop_assert_eq!(
            returned.as_ref().map(DropCounter::identity),
            Some(extra_identity)
        );
        let returned = returned.and_then(|item| stage.restore_front(item).err());
        proptest::prop_assert_eq!(
            returned.as_ref().map(DropCounter::identity),
            Some(extra_identity)
        );
        proptest::prop_assert_eq!(extra_drops.get(), 0);
        drop(returned);
        proptest::prop_assert_eq!(extra_drops.get(), 1);
        let mut accepted = None;
        proptest::prop_assert_eq!(
            stage.transfer_front(|item| {
                accepted = Some(item);
                Ok(())
            }),
            TransferProgress::Accepted
        );
        proptest::prop_assert_eq!(
            accepted.as_ref().map(DropCounter::identity),
            Some(first_identity)
        );
        proptest::prop_assert_eq!(stage.in_flight().map(DropCounter::identity), None);
        proptest::prop_assert_eq!(stage.len(), 1);
        proptest::prop_assert_eq!(
            stage
                .entries()
                .map(DropCounter::identity)
                .collect::<Vec<_>>(),
            vec![second_identity]
        );
        proptest::prop_assert_eq!(first_drops.get(), 0);
        proptest::prop_assert_eq!(second_drops.get(), 0);
        drop(accepted);
        proptest::prop_assert_eq!(first_drops.get(), 1);
        let second = stage.pop_front();
        proptest::prop_assert_eq!(
            second.as_ref().map(DropCounter::identity),
            Some(second_identity)
        );
        proptest::prop_assert_eq!(stage.len(), 0);
        let called = Cell::new(false);
        proptest::prop_assert_eq!(
            stage.transfer_front(|item| {
                called.set(true);
                Err(item)
            }),
            TransferProgress::Empty
        );
        proptest::prop_assert!(!called.get());
        drop(stage);
        proptest::prop_assert_eq!(second_drops.get(), 0);
        drop(second);
        proptest::prop_assert_eq!(second_drops.get(), 1);
        Ok(())
    }
}
