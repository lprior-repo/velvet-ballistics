#![forbid(unsafe_code)]

macro_rules! check_assert_eq {
    ($($args:tt)*) => { velvet_ballistics_workspace_tests::try_assert_eq!($($args)*)? };
}
macro_rules! check_condition {
    ($($args:tt)*) => { velvet_ballistics_workspace_tests::ensure!($($args)*)? };
}

#[path = "../../vb_compile/src/source_symbols.rs"]
mod source_symbols;
