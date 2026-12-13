use super::{CarrierError, ContinuationCarrierBudget, ContinuationCarrierHeader};
use std::sync::Arc;

#[derive(Debug)]
pub struct BoundedContinuationRecord {
    pub(super) bytes: Vec<u8>,
}
impl BoundedContinuationRecord {
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedContinuationCarrier {
    header: ContinuationCarrierHeader,
    component: Arc<Vec<u8>>,
}
impl OwnedContinuationCarrier {
    pub const fn header(&self) -> ContinuationCarrierHeader {
        self.header
    }

    pub fn component(&self) -> &[u8] {
        self.component.as_slice()
    }
}

#[derive(Debug)]
pub struct OwnedContinuationCarrierView<'a> {
    pub(super) header: ContinuationCarrierHeader,
    pub(super) component: &'a [u8],
}
impl<'a> OwnedContinuationCarrierView<'a> {
    pub const fn header(&self) -> ContinuationCarrierHeader {
        self.header
    }

    pub const fn component(&self) -> &'a [u8] {
        self.component
    }

    pub fn into_event(
        self,
        operation: &mut ContinuationCarrierBudget,
    ) -> Result<crate::JournalEvent, CarrierError> {
        if self.component.len() > operation.record_limit {
            return Err(
                vb_core::value_store::transport::CheckpointTransportError::Bound("whole_record")
                    .into(),
            );
        }
        operation.copy()?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(self.component.len())
            .map_err(|_| vb_core::value_store::transport::CheckpointTransportError::Allocation)?;
        bytes.extend_from_slice(self.component);
        Ok(crate::JournalEvent::RunContinuation {
            carrier: OwnedContinuationCarrier {
                header: self.header,
                component: Arc::new(bytes),
            },
        })
    }
}
