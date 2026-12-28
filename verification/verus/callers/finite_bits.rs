const CALLS: [&str; 1] = ["finite_bits::accepted"];

#[path = "crates/vb_core/src/value/finite.rs"]
mod finite_pins {
impl FiniteF64 {
    pub fn new(value: f64) -> CoreResult<Self> {
        if super::finite_bits::accepted(value.to_bits()) {
            Ok(Self(value))
        } else {
            Err(CoreError::NonFiniteNumber)
        }
    }

}
}

#[path = "crates/vb_core/src/value_store/transport/cursor.rs"]
mod cursor_pins {
impl CheckpointWireCursor<'a> {
    pub fn value(&mut self) -> Result<(), Error> {
        match self.unsigned(32)? {
            0 => Ok(()),
            1 => {
                if self.take(1)? > [1_u8].as_slice() {
                    return Err(Error::Malformed("bool"));
                }
                Ok(())
            }
            2 | 7 => self.unsigned(64).map(|_| ()),
            3 => {
                let bytes: [u8; 8] = self
                    .take(8)?
                    .try_into()
                    .map_err(|_| Error::Malformed("f64"))?;
                if !crate::value::finite_bits::accepted(u64::from_le_bytes(bytes)) {
                    return Err(Error::Malformed("f64"));
                }
                Ok(())
            }
            4..=6 => self.unsigned(32).map(|_| ()),
            _ => Err(Error::Malformed("slot_value")),
        }
    }

}
}
