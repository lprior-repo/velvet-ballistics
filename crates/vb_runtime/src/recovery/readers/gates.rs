#![forbid(unsafe_code)]

use super::{Checked, RowReader};
use crate::manual_gate::{BoundLedger, GateError, GateLedger, StoredBoundLedger};
use crate::shard::types::{BoundOpenGate, OpenGate};
use crate::{RuntimeError, RuntimeResult};
use vb_storage::JournalEvent;

/// The gates that wait for a decision.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct GateRows(Checked<GateLedger, GateError>);

impl GateRows {
    pub(crate) fn stored(&self) -> Option<Vec<OpenGate>> {
        self.0.state().ok().map(GateLedger::open)
    }

    pub(crate) fn from_stored(open: Vec<OpenGate>) -> Self {
        Self(Checked::holding(GateLedger::from_open(open)))
    }

    pub(crate) fn open(&self) -> RuntimeResult<Vec<OpenGate>> {
        self.0.state().map(GateLedger::open).map_err(refused)
    }
}

impl RowReader for GateRows {
    fn push(&mut self, row: &JournalEvent) {
        self.0.apply(|ledger| ledger.apply(row));
    }
}

/// The same for gates that are bound to their run. A receipt counts once, so the closed
/// gates and the used receipts stay known.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct BoundGateRows(Checked<BoundLedger, GateError>);

impl BoundGateRows {
    pub(crate) fn stored(&self) -> Option<StoredBoundLedger> {
        self.0.state().ok().map(BoundLedger::stored)
    }

    pub(crate) fn from_stored(stored: StoredBoundLedger) -> Self {
        Self(Checked::holding(BoundLedger::from_stored(stored)))
    }

    pub(crate) fn open(&self) -> RuntimeResult<Vec<BoundOpenGate>> {
        self.0.state().map(BoundLedger::open).map_err(refused)
    }
}

impl RowReader for BoundGateRows {
    fn push(&mut self, row: &JournalEvent) {
        self.0.apply(|ledger| ledger.apply(row));
    }
}

const fn refused(source: GateError) -> RuntimeError {
    RuntimeError::GateEvaluationFailed { source }
}
