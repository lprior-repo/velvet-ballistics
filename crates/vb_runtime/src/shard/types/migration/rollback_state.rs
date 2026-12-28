use super::custody_stage::{Accept, MigrationCustody, TransferProgress};
use super::index_plan::move_kernel;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RollbackPhase {
    TargetPrefix,
    SourcePrefix,
    SourceTail,
    Complete,
}

pub(crate) struct MigrationRollback {
    phase: RollbackPhase,
    target_original_remaining: usize,
}

impl MigrationRollback {
    pub(crate) fn prepare<T>(
        target: &MigrationCustody<T>,
        original_target_len: usize,
    ) -> Option<Self> {
        move_kernel::to_give_back(target.len(), original_target_len)?;
        Some(Self {
            phase: RollbackPhase::TargetPrefix,
            target_original_remaining: original_target_len,
        })
    }

    pub(crate) fn step<T>(
        &mut self,
        source: &mut MigrationCustody<T>,
        target: &mut MigrationCustody<T>,
        push_source: impl Accept<T>,
        push_target: impl Accept<T>,
    ) -> TransferProgress {
        match self.phase {
            RollbackPhase::TargetPrefix => self.restore_target_prefix(target, push_target),
            RollbackPhase::SourcePrefix => {
                let progress = target.transfer_front(push_source);
                if progress == TransferProgress::Empty {
                    self.phase = RollbackPhase::SourceTail;
                }
                progress
            }
            RollbackPhase::SourceTail => {
                let progress = source.transfer_front(push_source);
                if progress == TransferProgress::Empty {
                    self.phase = RollbackPhase::Complete;
                }
                progress
            }
            RollbackPhase::Complete => TransferProgress::Empty,
        }
    }

    fn restore_target_prefix<T>(
        &mut self,
        target: &mut MigrationCustody<T>,
        push_target: impl Accept<T>,
    ) -> TransferProgress {
        let Some(remaining) = self.target_original_remaining.checked_sub(1) else {
            self.phase = RollbackPhase::SourcePrefix;
            return TransferProgress::Empty;
        };
        let progress = target.transfer_front(push_target);
        if progress == TransferProgress::Accepted {
            self.target_original_remaining = remaining;
        }
        progress
    }

    pub(crate) fn is_complete(&self) -> bool {
        self.phase == RollbackPhase::Complete
    }
}

#[cfg(test)]
mod tests {
    use super::super::custody_stage::StageCreateError;
    use super::*;

    #[test]
    fn rollback_restores_both_original_fifos_after_refusal() -> proptest::test_runner::TestCaseResult
    {
        let mut source = MigrationCustody::try_new(2, 2)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        let mut target = MigrationCustody::try_new(2, 2)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        proptest::prop_assert_eq!(source.push_back(22), Ok(()));
        proptest::prop_assert_eq!(target.push_back(10), Ok(()));
        proptest::prop_assert_eq!(target.push_back(11), Ok(()));
        let mut rollback = MigrationRollback::prepare(&target, 1)
            .ok_or(StageCreateError::InvalidCapacity)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        let mut restored_source = Vec::new();
        let mut restored_target = Vec::new();
        proptest::prop_assert_eq!(
            rollback.step(&mut source, &mut target, Err, Err,),
            TransferProgress::Refused
        );
        proptest::prop_assert_eq!(target.len(), 2);
        for _ in 0..6 {
            rollback.step(
                &mut source,
                &mut target,
                |item| {
                    restored_source.push(item);
                    Ok(())
                },
                |item| {
                    restored_target.push(item);
                    Ok(())
                },
            );
        }
        proptest::prop_assert!(rollback.is_complete());
        proptest::prop_assert_eq!(restored_source, vec![11, 22]);
        proptest::prop_assert_eq!(restored_target, vec![10]);
        proptest::prop_assert_eq!(source.len(), 0);
        proptest::prop_assert_eq!(target.len(), 0);
        Ok(())
    }

    #[test]
    fn refusal_in_source_prefix_and_tail_retains_custody_and_retries_in_order()
    -> proptest::test_runner::TestCaseResult {
        let mut source = MigrationCustody::try_new(2, 2)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        let mut target = MigrationCustody::try_new(2, 2)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        proptest::prop_assert_eq!(source.push_back(22), Ok(()));
        proptest::prop_assert_eq!(target.push_back(10), Ok(()));
        proptest::prop_assert_eq!(target.push_back(11), Ok(()));
        let mut rollback = MigrationRollback::prepare(&target, 1)
            .ok_or(StageCreateError::InvalidCapacity)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        let mut restored_source = Vec::new();
        let mut restored_target = Vec::new();
        macro_rules! step_ok {
            () => {
                rollback.step(
                    &mut source,
                    &mut target,
                    |item| {
                        restored_source.push(item);
                        Ok(())
                    },
                    |item| {
                        restored_target.push(item);
                        Ok(())
                    },
                )
            };
        }
        proptest::prop_assert_eq!(step_ok!(), TransferProgress::Accepted);
        proptest::prop_assert_eq!(step_ok!(), TransferProgress::Empty);
        proptest::prop_assert_eq!(
            rollback.step(&mut source, &mut target, Err, Err),
            TransferProgress::Refused
        );
        proptest::prop_assert_eq!(target.len(), 1);
        proptest::prop_assert_eq!(restored_source.len(), 0);
        proptest::prop_assert_eq!(step_ok!(), TransferProgress::Accepted);
        proptest::prop_assert_eq!(step_ok!(), TransferProgress::Empty);
        proptest::prop_assert_eq!(
            rollback.step(&mut source, &mut target, Err, Err),
            TransferProgress::Refused
        );
        proptest::prop_assert_eq!(source.len(), 1);
        proptest::prop_assert!(!rollback.is_complete());
        proptest::prop_assert_eq!(step_ok!(), TransferProgress::Accepted);
        proptest::prop_assert_eq!(step_ok!(), TransferProgress::Empty);
        proptest::prop_assert!(rollback.is_complete());
        proptest::prop_assert_eq!(restored_target, vec![10]);
        proptest::prop_assert_eq!(restored_source, vec![11, 22]);
        Ok(())
    }

    #[test]
    fn invalid_prefix_length_leaves_custody_unchanged() -> proptest::test_runner::TestCaseResult {
        let mut target = MigrationCustody::try_new(1, 1)
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        proptest::prop_assert_eq!(target.push_back(10), Ok(()));
        proptest::prop_assert_eq!(
            MigrationRollback::prepare(&target, 2)
                .map(|rollback| rollback.target_original_remaining),
            None
        );
        proptest::prop_assert_eq!(target.entries().copied().collect::<Vec<_>>(), vec![10]);
        Ok(())
    }
}
