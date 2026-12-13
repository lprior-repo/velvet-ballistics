#![forbid(unsafe_code)]

use super::{RecoveryCannotResumeState, RecoveryFrameSeed, RecoveryRuntimeSummary};

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RecoveryHydration {
    Summary(RecoveryRuntimeSummary),
    FrameSeed(RecoveryFrameSeedProduct),
}

impl RecoveryHydration {
    #[must_use]
    pub const fn from_summary(summary: RecoveryRuntimeSummary) -> Self {
        Self::Summary(summary)
    }

    #[must_use]
    pub fn from_frame_seed(seed: RecoveryFrameSeed) -> Self {
        Self::FrameSeed(RecoveryFrameSeedProduct::from_seed(seed))
    }

    #[must_use]
    pub fn summary(&self) -> RecoveryRuntimeSummary {
        match self {
            Self::Summary(summary) => *summary,
            Self::FrameSeed(product) => product.summary(),
        }
    }

    #[must_use]
    pub const fn frame_seed_product(&self) -> Option<&RecoveryFrameSeedProduct> {
        match self {
            Self::FrameSeed(product) => Some(product),
            Self::Summary(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RecoveryFrameSeedProduct {
    CannotResume(NonResumableRecoveryFrameSeedProduct),
    Resumable(ResumableRecoveryFrameSeedProduct),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NonResumableRecoveryFrameSeedProduct {
    seed: RecoveryFrameSeed,
    cannot_resume: RecoveryCannotResumeState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumableRecoveryFrameSeedProduct {
    seed: RecoveryFrameSeed,
}

impl RecoveryFrameSeedProduct {
    #[must_use]
    pub fn from_seed(seed: RecoveryFrameSeed) -> Self {
        let cannot_resume = seed.cannot_resume_state();
        if cannot_resume.is_resumable() {
            Self::Resumable(ResumableRecoveryFrameSeedProduct { seed })
        } else {
            Self::CannotResume(NonResumableRecoveryFrameSeedProduct {
                seed,
                cannot_resume,
            })
        }
    }

    #[must_use]
    pub fn summary(&self) -> RecoveryRuntimeSummary {
        self.seed().summary
    }

    #[must_use]
    pub const fn cannot_resume_state(&self) -> RecoveryCannotResumeState {
        match self {
            Self::CannotResume(product) => product.cannot_resume,
            Self::Resumable(_) => RecoveryCannotResumeState::RESUMABLE,
        }
    }

    #[must_use]
    pub const fn is_resumable(&self) -> bool {
        matches!(self, Self::Resumable(_))
    }

    #[must_use]
    pub const fn seed(&self) -> &RecoveryFrameSeed {
        match self {
            Self::CannotResume(product) => &product.seed,
            Self::Resumable(product) => &product.seed,
        }
    }

    #[must_use]
    pub const fn cannot_resume_product(&self) -> Option<&NonResumableRecoveryFrameSeedProduct> {
        match self {
            Self::CannotResume(product) => Some(product),
            Self::Resumable(_) => None,
        }
    }
}

impl std::ops::Deref for RecoveryFrameSeedProduct {
    type Target = RecoveryFrameSeed;

    fn deref(&self) -> &Self::Target {
        self.seed()
    }
}

impl PartialEq<RecoveryFrameSeed> for RecoveryFrameSeedProduct {
    fn eq(&self, other: &RecoveryFrameSeed) -> bool {
        self.seed() == other
    }
}

impl NonResumableRecoveryFrameSeedProduct {
    #[must_use]
    pub fn summary(&self) -> RecoveryRuntimeSummary {
        self.seed.summary
    }

    #[must_use]
    pub const fn cannot_resume_state(&self) -> RecoveryCannotResumeState {
        self.cannot_resume
    }

    #[must_use]
    pub const fn seed(&self) -> &RecoveryFrameSeed {
        &self.seed
    }
}

impl ResumableRecoveryFrameSeedProduct {
    #[must_use]
    pub fn summary(&self) -> RecoveryRuntimeSummary {
        self.seed.summary
    }

    #[must_use]
    pub const fn seed(&self) -> &RecoveryFrameSeed {
        &self.seed
    }
}
