const CALLS: [&str; 2] = ["connection_policy::room", "connection_policy::starts_clock"];

#[path = "crates/vb_ipc/src/server/reactor.rs"]
mod reactor {
impl IpcServer {
    fn room(&self, first_new: usize) -> Room {
        let fresh = self
            .clients
            .keys()
            .filter(|token| **token >= first_new)
            .count();
        connection_policy::room(self.clients.len(), fresh, MAX_CLIENTS)
    }

    fn admit_client(&mut self, stream: mio::net::UnixStream, first_new: usize) {
        let placed = match self.room(first_new) {
            Room::Free => true,
            Room::Displace => self.displace_idlest(first_new),
            Room::Wait => false,
        };
        let admitted = if placed {
            self.register_client(stream)
        } else {
            Err(IpcServerError::TooManyClients)
        };
        if let Err(error) = admitted {
            self.rejected_clients = self.rejected_clients.saturating_add(1);
            self.last_client_error = Some(error);
        }
    }

    fn displace_idlest(&mut self, first_new: usize) -> bool {
        let idlest = self
            .clients
            .iter()
            .filter(|(token, _)| **token < first_new)
            .min_by_key(|(token, client)| (client.last_activity, **token))
            .map(|(token, _)| *token);
        let Some(token) = idlest else {
            return false;
        };
        self.remove_client(token);
        self.displaced_clients = self.displaced_clients.saturating_add(1);
        true
    }

}
}

#[path = "crates/vb_ipc/src/server/connection_io.rs"]
mod connection_io {
fn read_request_chunk(
    client: &mut ClientConnection,
    remaining: usize,
) -> Result<Option<ReadProgress>, IpcServerError> {
    let mut scratch = [0; 4096];
    let writable = scratch
        .get_mut(..remaining.min(4096))
        .ok_or(IpcServerError::ReadBufferTooLarge)?;
    match client.stream.read(writable) {
        Ok(0) => Ok(Some(ReadProgress::Closed)),
        Ok(count) => {
            if connection_policy::starts_clock(client.read_buffer.len()) {
                client.last_activity = super::now();
            }
            super::append_read_bytes(&mut client.read_buffer, &scratch, count)?;
            Ok(None)
        }
        Err(source) if source.kind() == std::io::ErrorKind::WouldBlock => {
            client.read_ready = false;
            Ok(Some(ReadProgress::Incomplete))
        }
        Err(source) if source.kind() == std::io::ErrorKind::Interrupted => Ok(None),
        Err(source) => Err(IpcServerError::RequestReadFailed { source }),
    }
}

}
