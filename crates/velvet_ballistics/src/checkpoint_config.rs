//! Server checkpoint policy. A zero interval disables both writing and recovery.
#![forbid(unsafe_code)]

pub(crate) const MAX_BYTES: usize = 1_048_576;
const ENABLED_INTERVAL: u64 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CheckpointMode {
    Shadow,
    On,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CheckpointConfig {
    every_rows: u64,
    max_bytes: usize,
    mode: CheckpointMode,
}

impl Default for CheckpointConfig {
    fn default() -> Self {
        Self {
            every_rows: 0,
            max_bytes: MAX_BYTES,
            mode: CheckpointMode::Shadow,
        }
    }
}

impl CheckpointConfig {
    pub(crate) const fn new(
        every_rows: u64,
        max_bytes: usize,
        mode: CheckpointMode,
    ) -> Result<Self, &'static str> {
        if max_bytes == 0 || max_bytes > MAX_BYTES {
            return Err("--checkpoint-max-bytes must be in 1..=1048576");
        }
        Ok(Self {
            every_rows,
            max_bytes,
            mode,
        })
    }

    pub(crate) fn parse(
        rows: Option<&str>,
        bytes: Option<&str>,
        mode: Option<&str>,
    ) -> Result<Self, &'static str> {
        // Only a mode or a positive interval opts in. An explicit zero wins.
        let interval = match rows {
            Some(raw) => raw
                .parse()
                .map_err(|_| "--checkpoint-every-rows requires a nonnegative u64")?,
            None if mode.is_some() => ENABLED_INTERVAL,
            None => 0,
        };
        let cap = bytes
            .map(str::parse)
            .transpose()
            .map_err(|_| "--checkpoint-max-bytes requires an unsigned integer")?
            .unwrap_or(MAX_BYTES);
        let policy = match mode {
            Some("on") => CheckpointMode::On,
            None | Some("shadow") => CheckpointMode::Shadow,
            _ => return Err("--checkpoint-mode must be shadow or on"),
        };
        Self::new(interval, cap, policy)
    }

    pub(crate) const fn enabled(self) -> bool {
        self.every_rows != 0
    }
    pub(crate) const fn every_rows(self) -> u64 {
        self.every_rows
    }
    pub(crate) const fn max_bytes(self) -> usize {
        self.max_bytes
    }
    pub(crate) const fn mode(self) -> CheckpointMode {
        self.mode
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkpoint_disabled_unless_requested() -> Result<(), String> {
        let off = CheckpointConfig::default();
        check_condition!(!off.enabled());
        check_assert_eq!(off.every_rows(), 0);
        check_assert_eq!(off.max_bytes(), 1_048_576);
        check_assert_eq!(off.mode(), CheckpointMode::Shadow);
        check_assert_eq!(CheckpointConfig::parse(None, None, None)?, off);
        check_condition!(!CheckpointConfig::parse(Some("0"), None, Some("on"))?.enabled());
        Ok(())
    }

    #[test]
    fn checkpoint_size_is_bounded_in_every_mode() -> Result<(), String> {
        for mode in [CheckpointMode::On, CheckpointMode::Shadow] {
            for rows in [0, 1, u64::MAX] {
                for bytes in [0, 1_048_577, usize::MAX] {
                    check_condition!(CheckpointConfig::new(rows, bytes, mode).is_err());
                }
                for bytes in [1, 1_048_576] {
                    let cfg = CheckpointConfig::new(rows, bytes, mode)?;
                    check_assert_eq!(cfg.enabled(), rows != 0);
                    check_assert_eq!(cfg.max_bytes(), bytes);
                    check_assert_eq!(cfg.mode(), mode);
                }
            }
        }
        Ok(())
    }
}
