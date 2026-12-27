#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ShardDirective {
    Continue,

    Suspend,

    Cancel,

    Barrier,

    Migrate { target: u32 },

    Shutdown,
}

#[cfg(test)]
mod tests;
