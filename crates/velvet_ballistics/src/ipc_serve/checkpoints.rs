//! The startup policy stays with the waiting queue across capacity retries.
use super::checkpoint_stats::CheckpointStats;
use crate::checkpoint_config::{CheckpointConfig, CheckpointMode};
use vb_core::RunId;
use vb_runtime::recovery::image::ImageRefusal;
use vb_runtime::runtime::{CheckpointRejection, CheckpointReport, CheckpointStartup, Runtime};

#[derive(Default)]
pub(super) struct Checkpoints {
    policy: CheckpointStartup,
    stats: CheckpointStats,
}

fn mode(config: CheckpointConfig) -> CheckpointStartup {
    if !config.enabled() {
        return CheckpointStartup::Off;
    }
    let max_bytes = config.max_bytes();
    match config.mode() {
        CheckpointMode::Shadow => CheckpointStartup::Shadow { max_bytes },
        CheckpointMode::On => CheckpointStartup::On { max_bytes },
    }
}

fn label(reason: CheckpointRejection) -> &'static str {
    use CheckpointRejection as Reject;
    match reason {
        Reject::Storage => "Storage",
        Reject::Missing => "Missing",
        Reject::OutsideJournal => "OutsideJournal",
        Reject::PrefixMismatch => "PrefixMismatch",
        Reject::Replay => "Replay",
        Reject::NotResumable => "NotResumable",
        Reject::Install => "Install",
        Reject::Image(image) => match image {
            ImageRefusal::TooLarge => "Image.TooLarge",
            ImageRefusal::Foreign => "Image.Foreign",
            ImageRefusal::Format => "Image.Format",
            ImageRefusal::Rules => "Image.Rules",
            ImageRefusal::Length => "Image.Length",
            ImageRefusal::Digest => "Image.Digest",
            ImageRefusal::Body { .. } => "Image.Body",
            ImageRefusal::Plan => "Image.Plan",
            ImageRefusal::Run { .. } => "Image.Run",
        },
    }
}

impl Checkpoints {
    pub(super) fn new(config: CheckpointConfig) -> Self {
        Self {
            policy: mode(config),
            stats: CheckpointStats::default(),
        }
    }

    pub(super) fn recover(
        &mut self,
        runtime: &mut Runtime,
        run: RunId,
    ) -> Result<(), vb_runtime::RuntimeError> {
        if self.policy == CheckpointStartup::Off {
            return runtime.recover_stored_run(run);
        }
        let mut report = CheckpointReport::default();
        let result = runtime.recover_stored_run_with_checkpoint(run, self.policy, &mut report);
        self.stats.record(
            report.selected.map(|seq| seq.get()),
            report.shadow_match,
            report.rejected.into_iter().map(label),
        );
        result
    }

    pub(super) fn take_lines(&mut self) -> Vec<String> {
        self.stats.take_lines()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_zero_beats_on_and_modes_preserve_caps() -> Result<(), String> {
        let parse = |rows, name| CheckpointConfig::parse(rows, Some("71"), Some(name)).map(mode);
        check_assert_eq!(mode(CheckpointConfig::default()), CheckpointStartup::Off);
        check_assert_eq!(parse(Some("0"), "on")?, CheckpointStartup::Off);
        check_assert_eq!(
            parse(None, "shadow")?,
            CheckpointStartup::Shadow { max_bytes: 71 }
        );
        check_assert_eq!(
            parse(Some("1"), "on")?,
            CheckpointStartup::On { max_bytes: 71 }
        );
        Ok(())
    }

    #[test]
    fn reason_keys_do_not_retain_identifiers_or_body_details() {
        let image = CheckpointRejection::Image;
        assert_eq!(
            label(image(ImageRefusal::Run {
                expected: RunId::new(1),
                found: RunId::new(2)
            })),
            "Image.Run"
        );
        assert_eq!(
            label(image(ImageRefusal::Body { part: "sensitive" })),
            "Image.Body"
        );
    }
}

#[cfg(test)]
#[path = "checkpoint_recovery_controls.rs"]
mod checkpoint_recovery_controls;
