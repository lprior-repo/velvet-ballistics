const CALLS: [&str; 1] = ["offset::forward"];

#[path = "crates/vb_core/src/ids/parts/chunk_001_custom_types.rs"]
mod ids {
    impl StepIdx {
        pub const fn checked_add(self, rhs: u16) -> Option<Self> {
            match offset::forward(self.0, rhs) {
                Some(value) => Some(Self(value)),
                None => None,
            }
        }
    }
    impl SlotIdx {
        pub const fn checked_add(self, rhs: u16) -> Option<Self> {
            match offset::forward(self.0, rhs) {
                Some(value) => Some(Self(value)),
                None => None,
            }
        }
    }
    impl ConstIdx {
        pub const fn checked_add(self, rhs: u16) -> Option<Self> {
            match offset::forward(self.0, rhs) {
                Some(value) => Some(Self(value)),
                None => None,
            }
        }
    }
}
