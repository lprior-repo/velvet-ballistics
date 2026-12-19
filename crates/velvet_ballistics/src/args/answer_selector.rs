#![forbid(unsafe_code)]

use vb_core::ids::SlotIdx;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AnswerSelector {
    pub(crate) slot: SlotIdx,
    pub(crate) boundary_seq: u64,
}

impl AnswerSelector {
    pub(crate) fn wire_ticket(self) -> u64 {
        u64::from(self.slot.get()) | SLOT_TICKET_FLAG
    }
}

const SLOT_TICKET_FLAG: u64 = 1 << 16;

#[cfg(test)]
mod tests {
    use super::AnswerSelector;
    use vb_core::ids::SlotIdx;

    #[test]
    fn wire_ticket_uses_disjoint_ranges() {
        let selector = |slot| AnswerSelector {
            slot,
            boundary_seq: 7,
        };
        assert_eq!(selector(SlotIdx::ZERO).wire_ticket(), 65_536);
        assert_eq!(selector(SlotIdx::new(u16::MAX)).wire_ticket(), 131_071);
    }
}
