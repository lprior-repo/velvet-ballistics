#![forbid(unsafe_code)]

//! Strict YAML profile limits.

use crate::yaml_error::{YamlError, YamlResult};

/// Strict YAML profile limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YamlLimits {
    /// Maximum source text size in bytes.
    pub max_source_bytes: usize,
    /// Maximum nesting depth.
    pub max_depth: u16,
    /// Maximum value nodes, including containers; mapping keys are excluded.
    pub max_nodes: u32,
    /// Maximum sequence length.
    pub max_sequence_len: usize,
    /// Maximum mapping entry count.
    pub max_mapping_entries: usize,
    /// Maximum scalar value length in bytes.
    pub max_scalar_bytes: usize,
}

impl YamlLimits {
    /// Validate that all configured limits are positive (non-zero).
    pub fn validate(&self) -> YamlResult<()> {
        if self.max_source_bytes == 0 {
            return Err(YamlError::FieldShape {
                field: "limits.max_source_bytes",
                expected: "positive integer",
            });
        }
        if self.max_depth == 0 {
            return Err(YamlError::FieldShape {
                field: "limits.max_depth",
                expected: "positive integer",
            });
        }
        if self.max_nodes == 0 {
            return Err(YamlError::FieldShape {
                field: "limits.max_nodes",
                expected: "positive integer",
            });
        }
        if self.max_sequence_len == 0 {
            return Err(YamlError::FieldShape {
                field: "limits.max_sequence_len",
                expected: "positive integer",
            });
        }
        if self.max_mapping_entries == 0 {
            return Err(YamlError::FieldShape {
                field: "limits.max_mapping_entries",
                expected: "positive integer",
            });
        }
        if self.max_scalar_bytes == 0 {
            return Err(YamlError::FieldShape {
                field: "limits.max_scalar_bytes",
                expected: "positive integer",
            });
        }
        Ok(())
    }
}

impl Default for YamlLimits {
    fn default() -> Self {
        Self {
            max_source_bytes: 1_048_576,
            max_depth: 64,
            max_nodes: 100_000,
            max_sequence_len: 10_000,
            max_mapping_entries: 1_024,
            max_scalar_bytes: 65_536,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_limits_are_valid() {
        assert_eq!(YamlLimits::default().validate(), Ok(()));
    }

    #[test]
    fn zero_limits_are_rejected() {
        let cases = [
            (
                YamlLimits {
                    max_source_bytes: 0,
                    ..YamlLimits::default()
                },
                "limits.max_source_bytes",
            ),
            (
                YamlLimits {
                    max_depth: 0,
                    ..YamlLimits::default()
                },
                "limits.max_depth",
            ),
            (
                YamlLimits {
                    max_nodes: 0,
                    ..YamlLimits::default()
                },
                "limits.max_nodes",
            ),
            (
                YamlLimits {
                    max_sequence_len: 0,
                    ..YamlLimits::default()
                },
                "limits.max_sequence_len",
            ),
            (
                YamlLimits {
                    max_mapping_entries: 0,
                    ..YamlLimits::default()
                },
                "limits.max_mapping_entries",
            ),
            (
                YamlLimits {
                    max_scalar_bytes: 0,
                    ..YamlLimits::default()
                },
                "limits.max_scalar_bytes",
            ),
        ];

        for (limits, field) in cases {
            assert_eq!(
                limits.validate(),
                Err(YamlError::FieldShape {
                    field,
                    expected: "positive integer",
                })
            );
        }
    }
}
