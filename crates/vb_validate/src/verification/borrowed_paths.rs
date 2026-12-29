#![forbid(unsafe_code)]

use crate::ValidationError;
use crate::gates::gate_08::validate_paths;
use vb_core::ids::{SlotIdx, SymbolId};
use vb_core::workflow::PathSegment;

// Gate 8 projects only accessors and the two counts. Match vb_core's original
// 0..=3 table and path bounds (empty, singleton, interior and final entries)
// without generating unrelated recursive workflow values. This is a bounded
// table proof, not a claim about the separate path depth limit of 16.
struct BoundedPath {
    root: SlotIdx,
    segments: [PathSegment; 3],
    depth: usize,
}
impl BoundedPath {
    fn any() -> Self {
        Self {
            root: kani::any(),
            segments: kani::any(),
            depth: usize::from(kani::any::<u8>().min(3)),
        }
    }
    fn view(&self) -> (SlotIdx, &[PathSegment]) {
        (self.root, &self.segments[..self.depth])
    }
    fn valid(&self, slots: u16, symbols: u32) -> bool {
        self.root.get() < slots
            && self.segments.iter().enumerate().all(|(i, s)| {
                i >= self.depth
                    || match s {
                        PathSegment::Field(symbol) => symbol.get() < symbols,
                        PathSegment::Index(index) => *index != u32::MAX,
                        _ => false,
                    }
            })
    }
}

fn bounded_parts() -> (bool, bool) {
    let table = [BoundedPath::any(), BoundedPath::any(), BoundedPath::any()];
    let len = usize::from(kani::any::<u8>().min(3));
    let accessors = &table[..len];
    let slots: u16 = kani::any();
    let symbols: u32 = kani::any();
    kani::cover(accessors.is_empty(), "zero accessors covered");
    kani::cover(accessors.len() == 3, "three accessors covered");
    kani::cover(
        accessors.iter().any(|a| a.depth == 3),
        "three path segments covered",
    );
    let valid = accessors.iter().all(|a| a.valid(slots, symbols));
    let accepted = crate::gates::gate_08::validate_paths(
        accessors.iter().map(BoundedPath::view),
        slots,
        symbols,
    )
    .is_ok();
    (accepted, valid)
}

#[kani::proof]
// Both nested iterators take at most three steps plus their final check.
#[kani::unwind(4)]
fn borrowed_gate_08_valid_bounded_parts_pass() {
    let (accepted, valid) = bounded_parts();
    kani::assert(
        accepted == valid,
        "Gate 8 accepts exactly the valid bounded paths",
    );
}

#[kani::proof]
// The gate accepts up to 16 segments. The seventeenth triggers the
// length check before iteration, so only 16 segments and the exit are read.
#[kani::unwind(17)]
fn borrowed_gate_08_full_structure_no_panic() {
    let too_deep: bool = kani::any();
    let segments = [PathSegment::Index(0); 17];
    let path = &segments[..if too_deep { 17 } else { 16 }];
    let result = validate_paths(std::iter::once((SlotIdx::ZERO, path)), 1, kani::any());
    if too_deep {
        assert!(matches!(
            result,
            Err(ValidationError::AccessorPathTooDeep {
                accessor_index: 0,
                depth: 17,
                max: 16
            })
        ));
    } else {
        assert!(result.is_ok());
    }
}

#[kani::proof]
// Six accessors, at most five segments and the final iterator check.
#[kani::unwind(7)]
fn borrowed_gate_08_mixed_accessor_paths() {
    let slot_count = kani::any::<u16>().max(3);
    let symbols_count = kani::any::<u32>().max(1);
    let sym0 = SymbolId::new(kani::any::<u32>().min(symbols_count - 1));
    let sym1 = SymbolId::new(kani::any::<u32>().min(symbols_count - 1));
    let index = || kani::any::<u32>().min(u32::MAX - 1);
    let [idx0, idx1, idx2, idx3, idx4, idx100] =
        [index(), index(), index(), index(), index(), index()];

    let mixed = [
        PathSegment::Field(sym0),
        PathSegment::Index(idx0),
        PathSegment::Field(sym1),
    ];
    let mut paths: [(SlotIdx, &[PathSegment]); 6] = [
        (SlotIdx::ZERO, &[]),
        (SlotIdx::ZERO, &[PathSegment::Field(sym0)]),
        (SlotIdx::ZERO, &[PathSegment::Index(idx0)]),
        (SlotIdx::ZERO, &mixed),
        (SlotIdx::new(1), &[PathSegment::Index(idx100)]),
        (
            SlotIdx::new(2),
            &[
                PathSegment::Index(idx0),
                PathSegment::Index(idx1),
                PathSegment::Index(idx2),
                PathSegment::Index(idx3),
                PathSegment::Index(idx4),
            ],
        ),
    ];
    let result = validate_paths(paths.iter().copied(), slot_count, symbols_count);
    kani::assert(result.is_ok(), "mixed accessor paths pass Gate 8");
    let mut invalid = mixed;
    invalid[1] = PathSegment::Index(u32::MAX);
    paths[3].1 = &invalid;
    paths[4].0 = SlotIdx::new(slot_count);
    assert!(matches!(
        validate_paths(paths.iter().copied(), slot_count, symbols_count),
        Err(ValidationError::AccessorPathInvalid {
            accessor_index: 3,
            segment_index: 1
        })
    ));
}
