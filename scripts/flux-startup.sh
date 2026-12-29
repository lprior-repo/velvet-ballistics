# Direct checkpoint-startup kernels. Pin the policy inputs, not merely their types.
startup=crates/vb_runtime/src/runtime/checkpoint_startup
choice=$startup/choice.rs
fit=$startup/fit.rs
grep -Fxq '#[path = "checkpoint_startup/choice.rs"]' "$startup.rs"
grep -Fxq '#[path = "checkpoint_startup/fit.rs"]' "$startup.rs"
grep -Fxq '        let shadow = matches!(mode, CheckpointStartup::Shadow { .. });' "$startup.rs"
grep -Fxq '        if choice::use_image(mode != CheckpointStartup::Off, shadow, candidate.is_some()) {' "$startup.rs"
sed -n '/^        if !fit::fits($/,/^        ) {$/p' "$startup.rs" | cmp - <(cat <<'CALL'
        if !fit::fits(
            covered.run == run,
            key.get(),
            covered.last.get(),
            last.seq().get(),
            digest == Some(image.digest),
        ) {
CALL
)
jq -e '[.functions[].def_path] | contains(["startup_choice::use_image", "startup_fit::fits"])' "$work/log/transitions-timings.json" >/dev/null
grep -Fxq 'fn(bool[enabled], bool[shadow], bool[selected]) -> bool[((selected && enabled) && !shadow)]' "$work/log/transitions.startup_choice-use_image.fhir"
grep -Fxq 'fn(bool[same_run], u64[key], u64[covered], u64[journal_last], bool[same_digest]) -> bool[(((same_run && same_digest) && (key == covered)) && (covered == journal_last))]' "$work/log/transitions.startup_fit-fits.fhir"

policy='    enabled && !shadow && selected'
mutant "$choice" "$policy" '    !shadow && selected' startup_disabled
mutant "$choice" "$policy" '    enabled && selected' startup_shadow
mutant "$choice" "$policy" '    enabled && !shadow' startup_missing
prefix='    same_run && key == covered && key == journal_last && same_digest'
mutant "$fit" "$prefix" '    key == covered && key == journal_last && same_digest' startup_foreign_run
mutant "$fit" "$prefix" '    same_run && key == journal_last && same_digest' startup_wrong_coverage
mutant "$fit" "$prefix" '    same_run && key == covered && same_digest' startup_wrong_journal
mutant "$fit" "$prefix" '    same_run && key == covered && key == journal_last' startup_wrong_digest
