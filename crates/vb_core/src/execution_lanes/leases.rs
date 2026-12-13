use crate::ids::StepIdx;

#[path = "lease_prepare.rs"]
mod preparation;
#[path = "group_storage.rs"]
pub(super) mod storage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneError {
    ZeroCapacity,
    CapacityOverPolicy,
    TotalOverPolicy,
    Allocate,
    Full,
    Exhausted,
    Stale,
    Foreign,
    DuplicateRelease,
    GenerationOverflow,
    InvalidGeneration,
    RepresentationOverflow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupId {
    owner: StepIdx,
    generation: u64,
}

impl GroupId {
    pub fn new(owner: StepIdx, generation: u64) -> Result<Self, LaneError> {
        if generation == 0 {
            return Err(LaneError::InvalidGeneration);
        }
        Ok(Self { owner, generation })
    }

    #[inline]
    pub const fn owner(&self) -> StepIdx {
        self.owner
    }

    #[inline]
    pub const fn generation(&self) -> u64 {
        self.generation
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaneToken {
    group: GroupId,
    physical_slot: u16,
    lease_generation: u64,
    item_ordinal: u32,
}

impl LaneToken {
    #[inline]
    pub const fn group(&self) -> GroupId {
        self.group
    }

    #[inline]
    pub const fn physical_slot(&self) -> u16 {
        self.physical_slot
    }

    #[inline]
    pub const fn lease_generation(&self) -> u64 {
        self.lease_generation
    }

    #[inline]
    pub const fn item_ordinal(&self) -> u32 {
        self.item_ordinal
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Slot {
    generation: u64,
    active_ordinal: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanePool {
    group: GroupId,
    slots: Vec<Slot>,
    cursor: usize,
    next_ordinal: u32,
    total_items: u32,
}

struct PreparedLease {
    index: usize,
    token: LaneToken,
    next_ordinal: u32,
    next_cursor: usize,
}

impl LanePool {
    pub fn new(
        group: &GroupId,
        total_items: u32,
        declared_cap: u16,
        max_total_items: u32,
        max_lanes: u16,
    ) -> Result<Self, LaneError> {
        if declared_cap == 0 {
            return Err(LaneError::ZeroCapacity);
        }
        if declared_cap > max_lanes {
            return Err(LaneError::CapacityOverPolicy);
        }
        if total_items > max_total_items {
            return Err(LaneError::TotalOverPolicy);
        }
        let cap_u32 = u32::from(declared_cap).min(total_items);
        let cap = usize::try_from(cap_u32).map_err(|_| LaneError::RepresentationOverflow)?;
        let mut slots = Vec::new();
        slots
            .try_reserve_exact(cap)
            .map_err(|_| LaneError::Allocate)?;
        slots.resize_with(cap, || Slot {
            generation: 0u64,
            active_ordinal: None,
        });

        Ok(LanePool {
            group: *group,
            slots,
            cursor: 0usize,
            next_ordinal: 0u32,
            total_items,
        })
    }

    fn find_free_slot(&self, start: usize) -> Option<usize> {
        (start..self.slots.len()).chain(0..start).find(|&index| {
            self.slots
                .get(index)
                .is_some_and(|slot| slot.active_ordinal.is_none())
        })
    }

    pub fn admit(&mut self) -> Result<LaneToken, LaneError> {
        let prepared = self.prepare_admission()?;
        let slot = self
            .slots
            .get_mut(prepared.index)
            .ok_or(LaneError::RepresentationOverflow)?;
        slot.generation = prepared.token.lease_generation;
        slot.active_ordinal = Some(prepared.token.item_ordinal);
        self.next_ordinal = prepared.next_ordinal;
        self.cursor = prepared.next_cursor;
        Ok(prepared.token)
    }

    pub(super) fn preview_admission(&self) -> Result<LaneToken, LaneError> {
        Ok(self.prepare_admission()?.token)
    }

    fn next_token(&self) -> Result<(usize, LaneToken), LaneError> {
        if self.next_ordinal >= self.total_items {
            return Err(LaneError::Exhausted);
        }
        let index = self.find_free_slot(self.cursor).ok_or(LaneError::Full)?;
        let slot = self
            .slots
            .get(index)
            .ok_or(LaneError::RepresentationOverflow)?;
        let lease_generation = slot
            .generation
            .checked_add(1)
            .ok_or(LaneError::GenerationOverflow)?;
        let physical_slot = u16::try_from(index).map_err(|_| LaneError::RepresentationOverflow)?;
        Ok((
            index,
            LaneToken {
                group: self.group,
                physical_slot,
                lease_generation,
                item_ordinal: self.next_ordinal,
            },
        ))
    }

    fn validated_slot(&self, token: LaneToken) -> Result<usize, LaneError> {
        if token.group != self.group {
            return Err(LaneError::Foreign);
        }
        let slot_idx = usize::from(token.physical_slot);
        let slot = self
            .slots
            .get(slot_idx)
            .ok_or(LaneError::RepresentationOverflow)?;
        if slot.generation != token.lease_generation {
            return Err(LaneError::Stale);
        }
        match slot.active_ordinal {
            None => return Err(LaneError::DuplicateRelease),
            Some(ord) if ord != token.item_ordinal => return Err(LaneError::Stale),
            Some(_) => {}
        }
        Ok(slot_idx)
    }

    pub fn release(&mut self, token: LaneToken) -> Result<(), LaneError> {
        let slot_idx = self.validated_slot(token)?;
        let slot_mut = self
            .slots
            .get_mut(slot_idx)
            .ok_or(LaneError::RepresentationOverflow)?;
        slot_mut.active_ordinal = None;
        Ok(())
    }

    pub fn validate_live(&self, token: LaneToken) -> Result<(), LaneError> {
        self.validated_slot(token).map(|_| ())
    }

    pub fn live_count(&self) -> usize {
        self.slots
            .iter()
            .filter(|slot| slot.active_ordinal.is_some())
            .count()
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
