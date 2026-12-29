# Direct checkpoint-startup kernels. Pin the policy inputs, not merely their types.
startup=crates/vb_runtime/src/runtime/checkpoint_startup
choice=$startup/choice.rs
fit=$startup/fit.rs
grep -Fxq '#[path = "checkpoint_startup/choice.rs"]' "$startup.rs"
grep -Fxq '#[path = "checkpoint_startup/fit.rs"]' "$startup.rs"
grep -Fxq '        let shadow = matches!(mode, CheckpointStartup::Shadow { .. });' "$startup.rs"
sed -n '/^        if choice::use_image(/,/^        }$/p' "$startup.rs" | cmp - <(cat <<'CALL'
        if choice::use_image(mode != CheckpointStartup::Off, shadow, candidate.is_some())
            && let Some(product) = candidate
        {
            return Ok(product);
        }
CALL
)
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

# The rollback path must pass clean refusal evidence, not just a failed install.
for pair in 'choice:pub fn recover_stored_run_with_checkpoint' 'fit:fn checked_candidate'; do
    caller=${pair#*:}
    pin=verification/verus/callers/checkpoint_${pair%%:*}.rs
    grep -Fxq "#[path = \"$startup.rs\"]" "$pin"
    sed -n "/^    $caller(/,/^    }$/p" "$pin" > "$work/startup.expected"
    sed -n "/^    $caller(/,/^    }$/p" "$startup.rs" > "$work/startup.actual"
    test -s "$work/startup.expected"
    cmp "$work/startup.expected" "$work/startup.actual"
done
worker=crates/vb_runtime/src/shard/checkpoint_due.rs
grep -Fxq 'pub(crate) mod checkpoint_due;' crates/vb_runtime/src/shard/mod.rs
jq -e '[.functions[].def_path] | contains(["startup_choice::retry_full", "startup_fit::boundary", "checkpoint_due::due", "checkpoint_due::end"])' "$work/log/transitions-timings.json" >/dev/null
grep -Fxq 'fn(bool[on], bool[selected], bool[refused], bool[clean]) -> bool[(((clean && refused) && selected) && on)]' "$work/log/transitions.startup_choice-retry_full.fhir"
grep -Fxq 'fn(usize[index], usize[len]) -> Option<usize[(index + 1)]>[(index < len)]' "$work/log/transitions.startup_fit-boundary.fhir"
grep -Fxq 'fn(u64[rows], u64[last], u64[every], bool[paused]) -> bool[((paused && (every > 0)) && ((last + every) <= rows))]' "$work/log/transitions.checkpoint_due-due.fhir"
grep -Fxq 'fn(u64[next], u64[synced]) -> u64[(if (synced <= (next + 256)) { synced } else { (next + 256) })]' "$work/log/transitions.checkpoint_due-end.fhir"

fallback='    on && selected && refused && clean'
mutant "$choice" "$fallback" '    selected && refused && clean' fallback_disabled
mutant "$choice" "$fallback" '    on && refused && clean' fallback_no_image
mutant "$choice" "$fallback" '    on && selected && clean' fallback_no_refusal
mutant "$choice" "$fallback" '    on && selected && refused' fallback_dirty
mutant "$fit" '        index.checked_add(1)' '        Some(index)' checkpoint_cut_before_row
mutant "$fit" '        None' '        Some(index)' checkpoint_cut_outside
elapsed='    paused && every != 0 && rows >= last && rows.saturating_sub(last) >= every'
mutant "$worker" "$elapsed" '    every != 0 && rows >= last && rows.saturating_sub(last) >= every' due_while_running
mutant "$worker" "$elapsed" '    paused && rows >= last && rows.saturating_sub(last) >= every' due_disabled
mutant "$worker" "$elapsed" '    paused && every != 0 && rows >= last && rows.saturating_sub(last) > every' due_exact_interval
mutant "$worker" "$elapsed" '    paused && every != 0 && rows >= last && rows >= every' due_ignores_last
fence='    if limit < synced { limit } else { synced }'
mutant "$worker" "$fence" '    synced' worker_unbounded_slice
mutant "$worker" "$fence" '    limit' worker_past_durable
