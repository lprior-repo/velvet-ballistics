impl RunFrame {
    pub fn read_slot(&self, slot: SlotIdx) -> CoreResult<&SlotValue> {
        self.cells
            .get(slot.as_usize())
            .ok_or(CoreError::SlotOutOfBounds { slot })?
            .value_ref()
            .ok_or(CoreError::SlotUninitialized { slot })
    }

    pub(crate) fn slot_cell(&self, slot: SlotIdx) -> Option<Option<&SlotValue>> {
        self.cells.get(slot.as_usize()).map(|cell| cell.value_ref())
    }

    pub fn write_slot(&mut self, slot: SlotIdx, value: SlotValue) -> CoreResult<()> {
        self.write_slot_with_taint(slot, value, Taint::Clean)
    }

    pub fn write_slot_with_taint(
        &mut self,
        slot: SlotIdx,
        value: SlotValue,
        taint: Taint,
    ) -> CoreResult<()> {
        let Some(cell) = self.cells.get_mut(slot.as_usize()) else {
            return Err(CoreError::SlotOutOfBounds { slot });
        };
        *cell = crate::value::SlotCell::value(value, taint);
        Ok(())
    }

    pub fn initialized_slots(&self) -> CoreResult<Vec<(SlotIdx, SlotValue, Taint)>> {
        self.cells
            .iter()
            .enumerate()
            .filter_map(initialized_slot_entry)
            .collect()
    }

    #[must_use]
    pub fn slots_snapshot(&self) -> Vec<Option<SlotValue>> {
        self.cells
            .iter()
            .map(|cell| cell.value_ref().copied())
            .collect()
    }

    #[must_use]
    pub fn written_slot_count(&self) -> u64 {
        self.cells.iter().fold(0, |count, cell| {
            count.saturating_add(u64::from(cell.is_initialized()))
        })
    }

    #[must_use]
    pub fn taint_snapshot(&self) -> Vec<Taint> {
        self.cells
            .iter()
            .map(|cell| cell.taint().map_or(Taint::Clean, |taint| taint))
            .collect()
    }

    #[must_use]
    pub fn states_snapshot(&self) -> Vec<StepState> {
        self.states.to_vec()
    }

    pub fn read_taint(&self, slot: SlotIdx) -> CoreResult<Taint> {
        let cell = self.cells.get(slot.as_usize());
        read_taint_cell(
            slot,
            cell.map(|cell| cell.is_initialized()),
            cell.and_then(|cell| cell.taint()),
        )
    }

    pub(crate) fn initialized_taint(&self, slot: SlotIdx) -> Option<Taint> {
        self.cells
            .get(slot.as_usize())
            .and_then(|cell| cell.taint())
    }

    pub fn write_taint(&mut self, slot: SlotIdx, taint: Taint) -> CoreResult<()> {
        let cell = self.cells.get_mut(slot.as_usize());
        let initialized = cell.as_ref().map(|cell| cell.is_initialized());
        let marker = cell.and_then(|cell| match cell {
            crate::value::SlotCell::Empty => None,
            crate::value::SlotCell::Value { taint, .. } => Some(taint),
        });
        write_taint_cell(slot, initialized, marker, taint)
    }
}
pub(crate) fn read_taint_cell(
    slot: SlotIdx,
    initialized: Option<bool>,
    marker: Option<Taint>,
) -> CoreResult<Taint> {
    match initialized {
        None => Err(CoreError::SlotOutOfBounds { slot }),
        Some(false) => Err(CoreError::SlotUninitialized { slot }),
        Some(true) => {
            let Some(marker) = marker else {
                return Err(CoreError::SlotOutOfBounds { slot });
            };
            Ok(marker)
        }
    }
}

pub(crate) fn write_taint_cell(
    slot: SlotIdx,
    initialized: Option<bool>,
    marker: Option<&mut Taint>,
    requested: Taint,
) -> CoreResult<()> {
    match initialized {
        None => Err(CoreError::SlotOutOfBounds { slot }),
        Some(false) => Err(CoreError::SlotUninitialized { slot }),
        Some(true) => {
            let Some(marker) = marker else {
                return Err(CoreError::SlotOutOfBounds { slot });
            };
            *marker = requested;
            Ok(())
        }
    }
}

#[cfg(test)]
mod slot_read_backing_characterization {
    use super::*;

    #[test]
    fn public_slot_read_preserves_backing_bounds_over_nominal_count()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut run = RunFrame::new(RunId::new(93), StepIdx::ZERO, 1, 1)?;
        run.write_slot(SlotIdx::new(0), SlotValue::Bool(false))?;
        run.slot_count = 0;
        let before = run.clone();
        check_assert_eq!(run.read_slot(SlotIdx::new(0)), Ok(&SlotValue::Bool(false)));
        check_assert_eq!(run, before);
        run.cells = Box::new([crate::value::SlotCell::empty()]);
        run.slot_count = u16::MAX;
        let before = run.clone();
        check_assert_eq!(
            run.read_slot(SlotIdx::new(0)),
            Err(CoreError::SlotUninitialized {
                slot: SlotIdx::new(0)
            })
        );
        check_assert_eq!(
            run.read_slot(SlotIdx::new(1)),
            Err(CoreError::SlotOutOfBounds {
                slot: SlotIdx::new(1)
            })
        );
        check_assert_eq!(run, before);
        run.cells = Box::new([]);
        let before = run.clone();
        check_assert_eq!(
            run.read_slot(SlotIdx::new(0)),
            Err(CoreError::SlotOutOfBounds {
                slot: SlotIdx::new(0)
            })
        );
        check_assert_eq!(run, before);
        Ok(())
    }
}
