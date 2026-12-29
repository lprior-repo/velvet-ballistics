/// Convert observed inclusive indices to frame lengths before frame validation.
pub(crate) fn dimensions(
    max_step: Option<u16>,
    max_slot: Option<u16>,
    min_step: Option<u16>,
) -> Option<(u16, u16, u16)> {
    let count = |index: Option<u16>| index.map_or(Some(0), |i| i.checked_add(1));
    Some((count(max_step)?, count(max_slot)?, min_step.unwrap_or(0)))
}

#[cfg(test)]
mod tests {
    use super::dimensions;

    #[test]
    fn snapshot_tail_dimension_edges() {
        assert_eq!(dimensions(None, None, None), Some((0, 0, 0)));
        assert_eq!(dimensions(None, Some(0), None), Some((0, 1, 0)));
        let last = u16::MAX - 1;
        assert_eq!(
            dimensions(Some(last), Some(last), Some(7)),
            Some((u16::MAX, u16::MAX, 7))
        );
        assert_eq!(dimensions(Some(u16::MAX), None, Some(0)), None);
        assert_eq!(dimensions(Some(0), Some(u16::MAX), Some(0)), None);
    }
}

#[cfg(kani)]
#[kani::proof]
fn hydrate_snapshot_tail_dimension_bounds() {
    let step: Option<u16> = kani::any();
    let slot: Option<u16> = kani::any();
    let first: Option<u16> = kani::any();
    let result = dimensions(step, slot, first);
    let overflow = step == Some(u16::MAX) || slot == Some(u16::MAX);
    assert_eq!(result.is_none(), overflow);
    if let Some((steps, slots, entry)) = result {
        assert_eq!(u32::from(steps), step.map_or(0, |s| u32::from(s) + 1));
        assert_eq!(u32::from(slots), slot.map_or(0, |s| u32::from(s) + 1));
        assert_eq!(entry, first.unwrap_or(0));
    }
}
