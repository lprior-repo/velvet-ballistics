const CALLS: [&str; 4] = [
    "frame_size::complete",
    "frame_size::admitted",
    "frame_size::total",
    "frame_size::missing",
];

#[path = "crates/vb_ipc/src/frame_types.rs"]
mod frame_types {
impl IpcFrame {
    pub fn new(
        header: IpcFrameHeader,
        payload: Bytes,
        max_payload: MaxPayloadBytes,
    ) -> Result<Self, IpcError> {
        let actual_len = payload.len();
        let expected_len = crate::error::u32_to_usize(header.payload_len)?;
        if !frame_size::complete(actual_len, expected_len) {
            return Err(IpcError::PayloadLengthMismatch {
                header: expected_len,
                actual: actual_len,
            });
        }

        let bounded = BoundedPayload::new(payload, max_payload)?;
        CommandFlags::validate(header.command, header.flags)?;

        Ok(Self {
            header,
            payload: bounded,
        })
    }
}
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
impl IpcServer {
    pub(crate) fn handle_readable(
        &mut self,
        token: usize,
        runtime: &mut Runtime,
        resolver: Option<&mut dyn WorkflowResolver>,
    ) -> Result<bool, IpcServerError> {
        match self.read_client_request(token) {
            Ok(ReadProgress::Closed) => Ok(true),
            Ok(ReadProgress::Incomplete) => Ok(false),
            Ok(ReadProgress::Request(header)) => {
                self.dispatch_request(ReadyRequest { token, header }, runtime, resolver)
            }
            Err(IpcServerError::FrameInvalid { source }) => self.reject_frame(token, source),
            Err(error) => Err(error),
        }
    }
    fn read_client_request(&mut self, token: usize) -> Result<ReadProgress, IpcServerError> {
        let Some(client) = self.clients.get_mut(&token) else {
            return Ok(ReadProgress::Closed);
        };
        if !client.write_buffer.is_empty() {
            return Ok(ReadProgress::Incomplete);
        }
        read_request(client)
    }
}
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

#[path = "crates/vb_ipc/src/server/handlers/command.rs"]
mod command {
pub fn handle_answer_ask(payload: &[u8], runtime: &mut Runtime) -> IpcResponse {
    let Ok(crate::IpcPayload::AnswerAskBound {
        run_id,
        ticket,
        boundary_seq,
        answer,
        taint,
    }) = decode_payload::<crate::IpcPayload>(payload)
    else {
        return IpcResponse::BadRequest;
    };
    if !crate::frame_size::admitted(answer.len(), MAX_ANSWER_ASK_BYTES) {
        return IpcResponse::PayloadError {
            diagnostic: crate::IpcError::PayloadDecodeFailed
                .diagnostic_code()
                .code(),
            message: String::from("answer payload exceeds maximum allowed size"),
        };
    }

    let Some(target) = answer_target_from_ticket(ticket) else {
        return IpcResponse::BadRequest;
    };
    let encoded_len = match u32::try_from(answer.len()) {
        Ok(len) => len,
        Err(_) => {
            return IpcResponse::RuntimeError {
                message: String::from("answer payload size exceeds u32::MAX"),
            };
        }
    };
    let value = match postcard::take_from_bytes::<SlotValue>(&answer) {
        Ok((v, [])) => v,
        Ok(_) | Err(_) => {
            return IpcResponse::RuntimeError {
                message: String::from("answer bytes are not valid postcard-encoded SlotValue"),
            };
        }
    };
    let pending = match target {
        AnswerTarget::Step(ask_step) => runtime.lookup_pending_ask_ticket(run_id, ask_step),
        AnswerTarget::Slot(slot) => runtime.lookup_pending_ask_ticket_for_slot(run_id, slot),
    };
    let Some(ticket) = pending.filter(|ticket| ticket.boundary_seq().get() == boundary_seq) else {
        return IpcResponse::BadRequest;
    };
    let answer_taint = taint.unwrap_or(Taint::Clean);
    if runtime
        .validate_slot_value(run_id, value, answer_taint)
        .is_err()
    {
        return IpcResponse::BadRequest;
    }
    let answer = AskAnswer {
        answer_slot: ticket.answer_slot(),
        ticket,
        value,
        taint: answer_taint,
        encoded_len,
    };

    match runtime.answer_ask_from_ipc(answer) {
        Ok(()) => IpcResponse::AcceptedRun {
            run_id: run_id.get(),
        },
        Err(e) => IpcResponse::RuntimeError {
            message: sanitize_runtime_error(&e),
        },
    }
}
pub fn handle_complete_action(payload: &[u8], runtime: &mut Runtime) -> IpcResponse {
    let Ok(crate::IpcPayload::CompleteActionTicket { ticket, output }) =
        decode_payload::<crate::IpcPayload>(payload)
    else {
        return IpcResponse::BadRequest;
    };

    if !crate::frame_size::admitted(output.len(), MAX_ACTION_OUTPUT_LEN) {
        return IpcResponse::PayloadError {
            diagnostic: crate::IpcError::PayloadDecodeFailed
                .diagnostic_code()
                .code(),
            message: String::from("action output exceeds maximum allowed size"),
        };
    }
    if !runtime.is_pending_action_ticket(ticket) {
        return IpcResponse::BadRequest;
    }
    let decoded_output = match decode_payload::<crate::IpcActionOutputPayload>(&output) {
        Ok(d) => d,
        Err(response) => return response,
    };
    if runtime
        .validate_slot_value(ticket.run, decoded_output.value, decoded_output.taint)
        .is_err()
    {
        return IpcResponse::BadRequest;
    }
    let Some(output_len) = postcard::serialize_with_flavor(
        &decoded_output.value,
        postcard::ser_flavors::Size::default(),
    )
    .ok()
    .and_then(|len| u32::try_from(len).ok()) else {
        return IpcResponse::PayloadError {
            diagnostic: crate::IpcError::PayloadEncodeFailed
                .diagnostic_code()
                .code(),
            message: crate::IpcError::PayloadEncodeFailed.to_string(),
        };
    };
    match runtime.complete_action_from_ipc(ticket, decoded_output.into_action_output(output_len)) {
        Ok(()) => IpcResponse::AcceptedRun {
            run_id: ticket.run.get(),
        },
        Err(e) if complete_refusal_is_ownership(&e) => IpcResponse::BadRequest,
        Err(e) => IpcResponse::RuntimeError {
            message: sanitize_runtime_error(&e),
        },
    }
}
pub fn handle_fail_action(payload: &[u8], runtime: &mut Runtime) -> IpcResponse {
    let Ok(crate::IpcPayload::FailActionTicket { ticket, error }) =
        decode_payload::<crate::IpcPayload>(payload)
    else {
        return IpcResponse::BadRequest;
    };

    if !crate::frame_size::admitted(error.len(), MAX_ACTION_ERROR_LEN) {
        return IpcResponse::PayloadError {
            diagnostic: crate::IpcError::PayloadDecodeFailed
                .diagnostic_code()
                .code(),
            message: String::from("action error payload exceeds maximum allowed size"),
        };
    }
    if !runtime.is_pending_action_ticket(ticket) {
        return IpcResponse::BadRequest;
    }
    let failure = ActionFailure {
        code: ActionFailureCode::Unknown,
        retry_policy: RetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: payload_len(error.len()),
    };

    match runtime.fail_action_from_ipc(ticket, failure) {
        Ok(()) => IpcResponse::AcceptedRun {
            run_id: ticket.run.get(),
        },
        Err(e) if e.is_action_ownership_refusal() => IpcResponse::BadRequest,
        Err(e) => IpcResponse::RuntimeError {
            message: sanitize_runtime_error(&e),
        },
    }
}
}

#[path = "crates/vb_ipc/src/server/handlers/runs.rs"]
mod runs {
fn submit_input_error(submit: &SubmitRunPayload) -> Option<IpcResponse> {
    if crate::frame_size::admitted(submit.input.len(), MAX_SUBMIT_INPUT_LEN) {
        return None;
    }
    Some(IpcResponse::PayloadError {
        diagnostic: crate::IpcError::PayloadDecodeFailed
            .diagnostic_code()
            .code(),
        message: String::from("submit input exceeds maximum allowed size"),
    })
}
}
