use super::Campaign;

impl Campaign {
    pub(super) fn boundaries(&mut self) -> Result<(), String> {
        for (package, target, name) in [
            (
                "vb_yaml",
                "",
                "yaml_profile::profile_tests::duplicate_nested_key_exact",
            ),
            (
                "vb_expr",
                "helper_boundary_recovery",
                "has_rejects_dangling_key_in_direct_and_bytecode_apis",
            ),
            (
                "vb_compile",
                "digest_ask_determinism",
                "canonical_digest_is_deterministic_when_called_multiple_times_with_ask_and_timeout",
            ),
            (
                "vb_validate",
                "concurrent_gate_recovery",
                "gate_11_rejects_join_owned_by_wrong_start",
            ),
            (
                "vb_http",
                "",
                "decode::syntax_tests::target_duplicates_are_detected_after_key_escape_decoding_regardless_of_type",
            ),
            (
                "vb_ipc",
                "",
                "server::impl_tests::partial_write_exact::handle_writable_preserves_exact_bytes_after_positive_partial_progress",
            ),
            (
                "vb_ipc",
                "",
                "server::reactor::deadline_dst::fragmented_clients_obey_exact_idle_deadlines",
            ),
            (
                "velvet-ballistics",
                "ipc_process_crash_recovery",
                "real_ipc_process_recovers_untimed_ask_after_sigkill",
            ),
            (
                "velvet-ballistics-fuzz",
                "proptest_roundtrip_determinism",
                "proptest_journal_event_roundtrip",
            ),
        ] {
            if target.is_empty() {
                self.test(package, &["--lib"], &[name, "--exact"])?;
            } else {
                self.test(package, &["--test", target], &[])?;
            }
            self.passed.require(name)?;
            if package == "velvet-ballistics-fuzz" {
                self.passed.require("proptest_step_started_roundtrip")?;
            }
        }
        Ok(())
    }
}
