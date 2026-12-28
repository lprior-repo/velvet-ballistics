const CALLS: [&str; 1] = ["flag_policy::classify"];

#[path = "crates/vb_ipc/src/commands.rs"]
mod commands {
impl CommandFlags {
    pub fn validate(command: IpcCommand, raw: u16) -> Result<Self, IpcError> {
        use crate::flag_policy::Verdict;
        let reserved_mask = Self::reserved_global_mask();
        match crate::flag_policy::classify(raw, reserved_mask, Self::valid_mask(command)) {
            Verdict::Reserved => Err(IpcError::ReservedBitsSet {
                command,
                actual: raw,
                reserved_mask,
            }),
            Verdict::Invalid => Err(IpcError::InvalidCommandFlags {
                command,
                flags: raw,
            }),
            Verdict::Valid => Ok(Self { command, raw }),
        }
    }
}
}
