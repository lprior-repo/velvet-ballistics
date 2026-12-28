const CALLS: [&str; 3] = [
    "frame_size::admitted",
    "frame_size::total",
    "frame_size::missing",
];

#[path = "crates/vb_ipc/src/frame_types.rs"]
mod frame_types {
impl IpcFrameHeader {
    pub fn decode(
        bytes: &[u8; IPC_HEADER_LEN],
        max_payload: MaxPayloadBytes,
    ) -> Result<Self, IpcError> {
        let mut cursor = Cursor::new(bytes.as_slice());
        let magic = cursor
            .read_u32::<LittleEndian>()
            .map_err(|_| IpcError::HeaderDecodeFailed)?;
        if magic != IPC_MAGIC {
            return Err(IpcError::InvalidMagic { actual: magic });
        }

        let version = cursor
            .read_u16::<LittleEndian>()
            .map_err(|_| IpcError::HeaderDecodeFailed)?;
        if version != IPC_VERSION {
            return Err(IpcError::UnsupportedVersion { actual: version });
        }

        let command = IpcCommand::from_u16(
            cursor
                .read_u16::<LittleEndian>()
                .map_err(|_| IpcError::HeaderDecodeFailed)?,
        )?;
        let flags = cursor
            .read_u16::<LittleEndian>()
            .map_err(|_| IpcError::HeaderDecodeFailed)?;
        let reserved = cursor
            .read_u16::<LittleEndian>()
            .map_err(|_| IpcError::HeaderDecodeFailed)?;
        if reserved != 0 {
            return Err(IpcError::ReservedNonZero { actual: reserved });
        }
        let correlation = cursor
            .read_u64::<LittleEndian>()
            .map_err(|_| IpcError::HeaderDecodeFailed)?;
        let payload_len = cursor
            .read_u32::<LittleEndian>()
            .map_err(|_| IpcError::HeaderDecodeFailed)?;
        let payload_len_usize = crate::error::u32_to_usize(payload_len)?;
        if !frame_size::admitted(payload_len_usize, max_payload.get()) {
            return Err(IpcError::PayloadTooLarge {
                actual: payload_len_usize,
                limit: max_payload.get(),
            });
        }
        CommandFlags::validate(command, flags)?;

        Ok(Self {
            command,
            flags,
            correlation,
            payload_len,
        })
    }

}
}

#[path = "crates/vb_ipc/src/frame.rs"]
mod frame {
pub fn validate_frame_bounds(
    header: &IpcFrameHeader,
    max_payload: MaxPayloadBytes,
) -> Result<(), IpcError> {
    let Ok(payload_len) = usize::try_from(header.payload_len) else {
        return Err(IpcError::PayloadLengthOutOfRange {
            actual: header.payload_len,
        });
    };
    if !crate::frame_size::admitted(payload_len, max_payload.get()) {
        return Err(IpcError::PayloadTooLarge {
            actual: payload_len,
            limit: max_payload.get(),
        });
    }
    Ok(())
}

}

#[path = "crates/vb_ipc/src/server/helpers/mod.rs"]
mod helpers {
pub fn append_read_bytes(
    read_buffer: &mut Vec<u8>,
    temp_buf: &[u8; 4096],
    bytes_read: usize,
) -> Result<(), IpcServerError> {
    let read_slice = temp_buf
        .get(..bytes_read)
        .ok_or(IpcServerError::FrameInvalid {
            source: IpcError::PayloadLengthMismatch {
                header: 4096,
                actual: bytes_read,
            },
        })?;
    let next_len = read_buffer
        .len()
        .checked_add(read_slice.len())
        .ok_or(IpcServerError::ReadBufferTooLarge)?;
    let max_buffer = IPC_HEADER_LEN
        .checked_add(MaxPayloadBytes::DEFAULT.get())
        .ok_or(IpcServerError::ReadBufferTooLarge)?;
    if next_len > max_buffer {
        return Err(IpcServerError::ReadBufferTooLarge);
    }
    read_buffer
        .try_reserve(read_slice.len())
        .map_err(|_| IpcServerError::ReadBufferTooLarge)?;
    read_buffer.extend_from_slice(read_slice);
    Ok(())
}

pub fn frame_total_len(header: &IpcFrameHeader) -> Result<usize, IpcServerError> {
    let payload_len =
        usize::try_from(header.payload_len).map_err(|_| IpcServerError::FrameInvalid {
            source: IpcError::PayloadLengthOutOfRange {
                actual: header.payload_len,
            },
        })?;
    crate::frame_size::total(IPC_HEADER_LEN, payload_len).ok_or(IpcServerError::ReadBufferTooLarge)
}

}

#[path = "crates/vb_ipc/src/server/connection_io.rs"]
mod connection_io {
fn read_request(client: &mut ClientConnection) -> Result<ReadProgress, IpcServerError> {
    for _ in 0..IO_OPERATIONS_PER_TURN {
        let remaining = request_remaining(client)?;
        if remaining == 0 {
            return completed_request(client);
        }
        if let Some(progress) = read_request_chunk(client, remaining)? {
            return Ok(progress);
        }
    }
    client.read_ready = true;
    Ok(ReadProgress::Incomplete)
}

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

fn request_remaining(client: &mut ClientConnection) -> Result<usize, IpcServerError> {
    let length = client.read_buffer.len();
    if length < 4 {
        return Ok(frame_size::missing(length, 4));
    }
    client.magic_state = validate_magic_early(&client.read_buffer)
        .map_err(|source| IpcServerError::FrameInvalid { source })?;
    if length < IPC_HEADER_LEN {
        return Ok(frame_size::missing(length, IPC_HEADER_LEN));
    }
    let bytes = super::read_buffer_header(&client.read_buffer)?;
    let header = IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT)
        .map_err(|source| IpcServerError::FrameInvalid { source })?;
    let total = super::frame_total_len(&header)?;
    Ok(frame_size::missing(length, total))
}

}
