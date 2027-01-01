//! Allocation-free qa1 decision path. Compiled separately without std by the profile gate.
#![forbid(unsafe_code, unused_must_use)]

const REQUIRED: u16 = 0xa000;
const ALLOWED: u16 = 0xa800;
pub(super) const ROWS: u8 = 16;

#[derive(Debug, PartialEq, Eq)]
pub enum Fault {
    MissingRequired,
    OutsidePolicy,
    InvalidRow,
    InvalidDecision,
}

pub struct Gate(u16);

impl Gate {
    pub(super) const fn admit(table: u16) -> Result<Self, Fault> {
        if table & !ALLOWED != 0 {
            return Err(Fault::OutsidePolicy);
        }
        if table & REQUIRED != REQUIRED {
            return Err(Fault::MissingRequired);
        }
        Ok(Self(table))
    }

    /// Truth table indexed by the four host input bits.
    #[must_use]
    pub const fn mask(&self) -> u16 {
        self.0
    }

    /// Evaluate the packed clean, owner, review and tests bits, low bit first.
    ///
    /// # Errors
    /// Rejects rows outside 0..16 or an inconsistent decision.
    pub const fn decide(&self, row: u8) -> Result<bool, Fault> {
        if row >= ROWS {
            return Err(Fault::InvalidRow);
        }
        let bit = 1_u16 << row;
        let decision = self.0 & bit != 0;
        // Check the selected bit again at its point of use.
        if decision && bit & ALLOWED == 0 {
            return Err(Fault::InvalidDecision);
        }
        if !decision && bit & REQUIRED != 0 {
            return Err(Fault::InvalidDecision);
        }
        Ok(decision)
    }
}
