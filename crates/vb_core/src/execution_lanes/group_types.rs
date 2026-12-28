#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupMode {
    ForEachOrdered,
    TogetherOrdered,
    FirstSuccess,
}
