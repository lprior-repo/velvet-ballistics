#![forbid(unsafe_code)]

use vb_core::ids::SlotIdx;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct EvidenceGapReport {
    pub count: u64,
    pub last_slot: Option<SlotIdx>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct DriveState {
    evidence_gaps: u64,
    last_gap_slot: Option<SlotIdx>,
    active_concurrent_lane: Option<vb_core::ids::StepIdx>,
}

impl DriveState {
    #[must_use]
    pub(crate) const fn new() -> Self {
        Self {
            evidence_gaps: 0,
            last_gap_slot: None,
            active_concurrent_lane: None,
        }
    }

    pub(crate) fn enter_concurrent_lane(
        &mut self,
        owner: vb_core::ids::StepIdx,
    ) -> Option<vb_core::ids::StepIdx> {
        self.active_concurrent_lane.replace(owner)
    }

    pub(crate) fn restore_concurrent_lane(&mut self, previous: Option<vb_core::ids::StepIdx>) {
        self.active_concurrent_lane = previous;
    }

    pub(crate) const fn active_concurrent_lane(&self) -> Option<vb_core::ids::StepIdx> {
        self.active_concurrent_lane
    }

    pub(crate) fn record_evidence_gap(&mut self, slot: SlotIdx) {
        self.evidence_gaps = self.evidence_gaps.saturating_add(1);
        self.last_gap_slot = Some(slot);
    }

    #[must_use]
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) const fn evidence_gaps(&self) -> u64 {
        self.evidence_gaps
    }

    #[must_use]
    pub(crate) const fn take_evidence_gaps_report(&mut self) -> EvidenceGapReport {
        let report = EvidenceGapReport {
            count: self.evidence_gaps,
            last_slot: self.last_gap_slot,
        };
        self.evidence_gaps = 0;
        self.last_gap_slot = None;
        report
    }
}
