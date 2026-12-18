#![forbid(unsafe_code)]

use bytes::Bytes;
use crossbeam_channel::{Receiver, Sender, TryRecvError, TrySendError};

use vb_core::{RunId, WorkflowDigest};

use crate::{BoundedPayload, IpcError, MaxPayloadBytes, QueueCapacity};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IngressFrame {
    run_id: RunId,
    workflow: WorkflowDigest,
    payload: BoundedPayload,
}

impl IngressFrame {
    pub fn new(
        run_id: RunId,
        workflow: WorkflowDigest,
        payload: Bytes,
        max_payload: MaxPayloadBytes,
    ) -> Result<Self, IpcError> {
        Ok(Self {
            run_id,
            workflow,
            payload: BoundedPayload::new(payload, max_payload)?,
        })
    }

    #[must_use]
    pub const fn run_id(&self) -> RunId {
        self.run_id
    }

    #[must_use]
    pub const fn workflow(&self) -> WorkflowDigest {
        self.workflow
    }

    #[must_use]
    pub const fn payload(&self) -> &BoundedPayload {
        &self.payload
    }
}

#[derive(Debug, Clone)]
pub struct MemoryIngressSender {
    sender: Sender<IngressFrame>,
}

impl MemoryIngressSender {
    pub fn try_submit(&self, frame: IngressFrame) -> Result<(), IpcError> {
        submit_to_sender(&self.sender, frame)
    }
}

#[derive(Debug)]
pub struct MemoryIngress {
    pub(crate) sender: Sender<IngressFrame>,
    pub(crate) receiver: Receiver<IngressFrame>,
}

impl MemoryIngress {
    #[must_use]
    pub fn bounded(capacity: QueueCapacity) -> Self {
        let (sender, receiver) = crossbeam_channel::bounded(capacity.get());
        Self { sender, receiver }
    }

    #[must_use]
    pub fn producer(&self) -> MemoryIngressSender {
        MemoryIngressSender {
            sender: self.sender.clone(),
        }
    }

    pub fn try_submit(&self, frame: IngressFrame) -> Result<(), IpcError> {
        submit_to_sender(&self.sender, frame)
    }

    pub fn try_recv(&self) -> Result<Option<IngressFrame>, IpcError> {
        match self.receiver.try_recv() {
            Ok(frame) => Ok(Some(frame)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(IpcError::Disconnected),
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.receiver.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.receiver.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn disconnect_sender(&mut self) {
        let (new_sender, _) = crossbeam_channel::bounded(1);
        self.sender = new_sender;
    }
}

fn submit_to_sender(sender: &Sender<IngressFrame>, frame: IngressFrame) -> Result<(), IpcError> {
    sender.try_send(frame).map_err(|e| match e {
        TrySendError::Full(_) => IpcError::Full,
        TrySendError::Disconnected(_) => IpcError::Disconnected,
    })
}

#[cfg(test)]
mod model;

#[cfg(test)]
#[path = "ingress/tests.rs"]
mod tests;
