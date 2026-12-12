#![forbid(unsafe_code)]
//! TigerBeetle VOPR-style deterministic storage and crash-recovery simulator.
//!
//! Exercises `vb_storage` across hundreds of seeded deterministic runs:
//! 1. Multi-run interleaved journal appends (`append_journaled`, `append_strict`,
//!    `append_strict_batch`), duplicate-event rejection, close/reopen durability
//!    across simulated crashes, and strict per-run event ordering & sequence
//!    monotonicity.
//! 2. Deterministic envelope/payload bit-flip, torn-tail truncation, and
//!    trailing-garbage fault injection on both in-memory codec wire records and
//!    raw on-disk Fjall records, verifying fail-closed decode rejection with
//!    zero silent corruption and blast-radius isolation for healthy runs.
//! 3. Full-journal and snapshot-plus-tail recovery equivalence
//!    (`events_for_run_full`, `events_for_run`, `recover_full_journal`,
//!    `recover_snapshot_plus_tail`, `recover_runtime_frame_seed_from_events`)
//!    across repeated close/reopen crash cycles.

use rand::rngs::StdRng;
use rand::Rng;
use vb_core::RunId;
use vb_storage::codec::{
    decode_journal_event, decode_record, decode_record_header, encode_record,
};
use vb_storage::constants::{
    KEYSPACE_RUN_EVENT, KEYSPACE_RUN_SNAPSHOT, MAGIC_JOURNAL_EVENT, MAGIC_SNAPSHOT,
    MAX_JOURNAL_EVENT_PAYLOAD_BYTES, MAX_SNAPSHOT_BYTES, RECORD_HEADER_BYTES,
};
use vb_storage::recovery::{
    ActionReplayTracker, RecoveryError, RunSnapshot, load_snapshot, recover_full_journal,
    recover_runtime_frame_seed_from_events,
};
use vb_storage::{EventSeq, FjallJournal, JournalError, KeyspaceProfile, RecordKind};

#[path = "vopr_deterministic_storage_sim/codec_faults.rs"]
mod codec_faults;
#[path = "vopr_deterministic_storage_sim/disk_faults.rs"]
mod disk_faults;
#[path = "vopr_deterministic_storage_sim/model.rs"]
mod model;

use codec_faults::{flip_one_byte_in_range, sample_codec_event};
use disk_faults::inject_raw_keyspace_corruption;
use model::{
    append_with_mode, ensure, random_digest, rng_for, verify_run_invariants, SimulatedRun,
};

type SimResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Invariants 1 & 3: 256 deterministic seeds (16 shards x 16 seeds) exercising
/// interleaved multi-run appends, duplicate-event rejection, snapshots, two
/// crash/reopen cycles per shard, sequence monotonicity, and full-journal plus
/// snapshot+tail recovery equivalence.
#[test]
fn vopr_multi_run_crash_recovery_durability_across_256_seeds() -> SimResult {
    const SHARDS: u64 = 16;
    const SEEDS_PER_SHARD: u64 = 16;
    const RUN_STRIDE: u64 = 8;

    for shard in 0..SHARDS {
        let temp = tempfile::tempdir()?;
        let mut shard_runs: Vec<SimulatedRun> = Vec::new();
        let mut shard_rngs: Vec<StdRng> = Vec::new();

        for local in 0..SEEDS_PER_SHARD {
            let seed = shard
                .checked_mul(SEEDS_PER_SHARD)
                .and_then(|base| base.checked_add(local))
                .ok_or("seed calculation overflow")?;
            let mut rng = rng_for(seed);
            let runs_in_seed = rng.random_range(2u64..=3u64);
            for local_run in 0..runs_in_seed {
                let raw_id = seed
                    .checked_mul(RUN_STRIDE)
                    .and_then(|base| base.checked_add(local_run))
                    .and_then(|v| v.checked_add(1))
                    .ok_or("run_id calculation overflow")?;
                let sim = SimulatedRun::new(seed, RunId::new(raw_id), &mut rng);
                shard_runs.push(sim);
            }
            shard_rngs.push(rng);
        }

        // Phase 1: Interleaved pre-crash writes + duplicate rejection check.
        {
            let journal = FjallJournal::open(temp.path(), None)?;
            let run_count = shard_runs.len();
            let mut step_rng = rng_for(shard.saturating_add(10_000));

            for _ in 0..run_count.saturating_mul(2) {
                let idx = step_rng.random_range(0..run_count);
                let batch_len = step_rng.random_range(1usize..=3usize);
                if let Some(sim) = shard_runs.get_mut(idx) {
                    let rng_idx = usize::try_from(
                        sim.seed
                            .checked_rem(SEEDS_PER_SHARD)
                            .ok_or("seed rem failed")?,
                    )?;
                    if let Some(rng) = shard_rngs.get_mut(rng_idx) {
                        append_with_mode(&journal, sim, rng, batch_len, false)?;
                    }
                }
            }

            // Verify duplicate-event fail-closed rejection on a committed event.
            if let Some(sample_run) = shard_runs.iter().find(|r| !r.model_events.is_empty())
                && let Some(first_event) = sample_run.model_events.first()
            {
                let dup_res = journal.append_journaled(first_event);
                ensure(
                    matches!(
                        dup_res,
                        Err(JournalError::DuplicateEvent { run, seq })
                            if run == sample_run.run && seq == first_event.seq()
                    ),
                    || {
                        format!(
                            "shard {shard} seed {}: expected DuplicateEvent, got {dup_res:?}",
                            sample_run.seed
                        )
                    },
                )?;
            }

            journal.persist_strict()?;
            // Drop simulates crash / process exit after durability barrier.
        }

        // Phase 2: Reopen after Crash #1, verify durability, write more events + snapshots.
        {
            let journal = FjallJournal::open(temp.path(), None)?;
            for sim in &shard_runs {
                verify_run_invariants(&journal, sim)?;
            }

            let mut phase2_rng = rng_for(shard.saturating_add(20_000));
            for sim in &mut shard_runs {
                let extra = phase2_rng.random_range(1usize..=4usize);
                append_with_mode(&journal, sim, &mut phase2_rng, extra, false)?;

                // Snapshot roughly 25% of runs with >= 2 events to exercise snapshot+tail.
                if sim.model_events.len() >= 2
                    && phase2_rng.random_bool(0.25)
                    && let Some(snapshot) = sim.make_snapshot_at_head()
                {
                    let snap_seq = snapshot.seq.get();
                    journal.put_snapshot(&snapshot)?;
                    sim.snapshot_seq = Some(snap_seq);
                }

                // Append post-snapshot tail events (including optional terminal events).
                let tail_count = phase2_rng.random_range(1usize..=3usize);
                append_with_mode(&journal, sim, &mut phase2_rng, tail_count, true)?;
            }

            journal.persist_strict()?;
            // Drop simulates Crash #2.
        }

        // Phase 3: Reopen after Crash #2, verify full-journal & snapshot+tail equivalence.
        {
            let journal = FjallJournal::open(temp.path(), None)?;
            for sim in &shard_runs {
                verify_run_invariants(&journal, sim)?;
            }
        }
    }

    Ok(())
}

/// Invariant 2 (In-Memory Codec): 300 deterministic seeds verifying fail-closed
/// rejection of envelope/payload bit-flips, torn-tail truncations, and trailing
/// garbage on both `JournalEvent` and `RunSnapshot` wire records.
#[test]
fn vopr_codec_bitflip_and_torn_tail_fault_injection_across_300_seeds() -> SimResult {
    const START_SEED: u64 = 1_000;
    const SEED_COUNT: u64 = 300;

    for offset in 0..SEED_COUNT {
        let seed = START_SEED
            .checked_add(offset)
            .ok_or("codec seed overflow")?;
        let mut rng = rng_for(seed);
        let event = sample_codec_event(seed, &mut rng)?;
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            event.record_kind(),
            event.seq().get(),
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;

        ensure(encoded.len() > RECORD_HEADER_BYTES, || {
            format!(
                "seed {seed}: encoded event len {} <= header {}",
                encoded.len(),
                RECORD_HEADER_BYTES
            )
        })?;

        // Clean decode baseline must match exactly.
        let (envelope, decoded) = decode_journal_event(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        ensure(decoded == event, || {
            format!("seed {seed}: clean round-trip decode mismatch")
        })?;
        ensure(
            envelope.sequence == event.seq().get()
                && envelope.record_kind == event.record_kind().id(),
            || format!("seed {seed}: envelope metadata mismatch"),
        )?;

        // 1. Targeted bit-flips across every region of the 60-byte envelope and payload:
        //    [0..4] magic, [4..16] schema/kind/flags, [16..24] seq/len,
        //    [24..56] BLAKE3 payload digest, [56..60] CRC32C, [60..len] payload.
        let regions: [(usize, usize); 6] = [
            (0, 4),
            (4, 16),
            (16, 24),
            (24, 56),
            (56, RECORD_HEADER_BYTES),
            (RECORD_HEADER_BYTES, encoded.len()),
        ];
        for (start, end) in regions {
            let flipped = flip_one_byte_in_range(&encoded, start, end, &mut rng)?;
            let res = decode_journal_event(
                &flipped,
                MAGIC_JOURNAL_EVENT,
                MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
            );
            ensure(res.is_err(), || {
                format!(
                    "seed {seed}: bit-flip in region {start}..{end} silently decoded as {res:?}"
                )
            })?;
        }

        // 2. Torn-tail truncations: empty, mid-header, exact header, and mid-payload.
        let mid_header = rng.random_range(1usize..RECORD_HEADER_BYTES);
        let mid_payload_end = encoded.len().saturating_sub(1);
        let mut trunc_points = vec![0usize, mid_header, RECORD_HEADER_BYTES];
        if mid_payload_end > RECORD_HEADER_BYTES {
            trunc_points.push(rng.random_range(RECORD_HEADER_BYTES..encoded.len()));
        }
        trunc_points.push(mid_payload_end);

        for cut in trunc_points {
            let truncated = encoded
                .get(..cut)
                .ok_or("invalid truncation slice bound")?;
            let res = decode_journal_event(
                truncated,
                MAGIC_JOURNAL_EVENT,
                MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
            );
            ensure(res.is_err(), || {
                format!("seed {seed}: torn tail len {cut} silently decoded as {res:?}")
            })?;
            if cut < RECORD_HEADER_BYTES {
                let hdr = decode_record_header(
                    truncated,
                    MAGIC_JOURNAL_EVENT,
                    MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
                );
                ensure(hdr.is_err(), || {
                    format!("seed {seed}: truncated header len {cut} silently decoded")
                })?;
            }
        }

        // 3. Trailing garbage bytes appended after valid record must fail closed.
        let extra_len = rng.random_range(1usize..=8usize);
        let mut with_garbage = encoded.clone();
        for _ in 0..extra_len {
            with_garbage.push(rng.random::<u8>());
        }
        let garbage_res = decode_journal_event(
            &with_garbage,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        ensure(garbage_res.is_err(), || {
            format!("seed {seed}: trailing garbage ({extra_len} bytes) silently accepted")
        })?;

        // 4. Snapshot wire record bit-flip + torn-tail fault injection.
        let snap = RunSnapshot {
            run: event.run_id(),
            seq: event.seq(),
            workflow: random_digest(&mut rng),
            slots: vec![rng.random::<u8>(), rng.random::<u8>(), rng.random::<u8>()],
            taint: vec![0, 1, 0],
        };
        let encoded_snap = encode_record(
            MAGIC_SNAPSHOT,
            RecordKind::Snapshot,
            snap.seq.get(),
            &snap,
            MAX_SNAPSHOT_BYTES,
        )?;
        let flipped_snap = flip_one_byte_in_range(&encoded_snap, 0, encoded_snap.len(), &mut rng)?;
        let flip_snap_res =
            decode_record::<RunSnapshot>(&flipped_snap, MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES);
        ensure(flip_snap_res.is_err(), || {
            format!("seed {seed}: bit-flipped snapshot silently decoded")
        })?;

        let snap_cut = rng.random_range(0usize..encoded_snap.len());
        let torn_snap = encoded_snap
            .get(..snap_cut)
            .ok_or("invalid snapshot truncation bound")?;
        let torn_snap_res =
            decode_record::<RunSnapshot>(torn_snap, MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES);
        ensure(torn_snap_res.is_err(), || {
            format!("seed {seed}: torn snapshot (len {snap_cut}) silently decoded")
        })?;
    }

    Ok(())
}

/// Invariant 2 (On-Disk Fjall Fault Injection): 24 deterministic seeds (6 shards
/// x 4 seeds) injecting raw bit-flips and torn-tail truncations directly into
/// `KEYSPACE_RUN_EVENT` and `KEYSPACE_RUN_SNAPSHOT`, verifying fail-closed
/// rejection on corrupted runs and blast-radius isolation for healthy runs.
#[test]
fn vopr_disk_corrupt_record_fail_closed_across_24_seeds() -> SimResult {
    const SHARDS: u64 = 6;
    const SEEDS_PER_SHARD: u64 = 4;
    const BASE_SEED: u64 = 2_000;

    for shard in 0..SHARDS {
        let temp = tempfile::tempdir()?;
        let mut corrupt_event_targets: Vec<(u64, RunId, EventSeq, Vec<u8>)> = Vec::new();
        let mut corrupt_snap_targets: Vec<(u64, RunId, EventSeq, Vec<u8>)> = Vec::new();
        let mut healthy_controls: Vec<SimulatedRun> = Vec::new();

        // Write clean runs and capture raw wire bytes to corrupt.
        {
            let journal = FjallJournal::open(temp.path(), None)?;
            for local in 0..SEEDS_PER_SHARD {
                let offset = shard
                    .checked_mul(SEEDS_PER_SHARD)
                    .and_then(|v| v.checked_add(local))
                    .ok_or("disk fault offset overflow")?;
                let seed = BASE_SEED
                    .checked_add(offset)
                    .ok_or("disk fault seed overflow")?;
                let mut rng = rng_for(seed);

                let base_id = offset
                    .checked_mul(4)
                    .and_then(|v| v.checked_add(1))
                    .ok_or("disk fault run_id overflow")?;
                let event_run = RunId::new(base_id);
                let snap_run = RunId::new(base_id.saturating_add(1));
                let control_run = RunId::new(base_id.saturating_add(2));

                let mut ev_sim = SimulatedRun::new(seed, event_run, &mut rng);
                append_with_mode(&journal, &mut ev_sim, &mut rng, 4, false)?;

                let target_idx = rng.random_range(0usize..ev_sim.model_events.len());
                let target_seq = EventSeq::new(u64::try_from(target_idx)?);
                let raw_event = journal
                    .get_event_bytes(event_run, target_seq)?
                    .ok_or("expected committed event bytes before corruption")?;
                let mutated_event = if rng.random_bool(0.5) {
                    flip_one_byte_in_range(&raw_event, 0, raw_event.len(), &mut rng)?
                } else {
                    let cut = rng.random_range(1usize..raw_event.len());
                    raw_event
                        .get(..cut)
                        .ok_or("invalid raw event cut")?
                        .to_vec()
                };
                corrupt_event_targets.push((seed, event_run, target_seq, mutated_event));

                let mut snap_sim = SimulatedRun::new(seed, snap_run, &mut rng);
                append_with_mode(&journal, &mut snap_sim, &mut rng, 3, false)?;
                let snapshot = snap_sim
                    .make_snapshot_at_head()
                    .ok_or("expected non-empty snapshot run")?;
                let encoded_snap = encode_record(
                    MAGIC_SNAPSHOT,
                    RecordKind::Snapshot,
                    snapshot.seq.get(),
                    &snapshot,
                    MAX_SNAPSHOT_BYTES,
                )?;
                let mutated_snap = if rng.random_bool(0.5) {
                    flip_one_byte_in_range(&encoded_snap, 0, encoded_snap.len(), &mut rng)?
                } else {
                    let cut = rng.random_range(1usize..encoded_snap.len());
                    encoded_snap
                        .get(..cut)
                        .ok_or("invalid raw snapshot cut")?
                        .to_vec()
                };
                corrupt_snap_targets.push((seed, snap_run, snapshot.seq, mutated_snap));

                let mut ctrl_sim = SimulatedRun::new(seed, control_run, &mut rng);
                append_with_mode(&journal, &mut ctrl_sim, &mut rng, 4, true)?;
                healthy_controls.push(ctrl_sim);
            }
            journal.persist_strict()?;
        }

        // Inject raw keyspace corruption while FjallJournal is closed.
        for (_seed, run, seq, bytes) in &corrupt_event_targets {
            let key = vb_storage::keys::run_event_key(*run, *seq)?;
            inject_raw_keyspace_corruption(
                temp.path(),
                KEYSPACE_RUN_EVENT,
                KeyspaceProfile::Hot,
                &key,
                bytes.clone(),
            )?;
        }
        for (_seed, run, seq, bytes) in &corrupt_snap_targets {
            let key = vb_storage::keys::run_snapshot_key(*run, *seq)?;
            inject_raw_keyspace_corruption(
                temp.path(),
                KEYSPACE_RUN_SNAPSHOT,
                KeyspaceProfile::Cold,
                &key,
                bytes.clone(),
            )?;
        }

        // Reopen and verify fail-closed detection + healthy run isolation.
        {
            let journal = FjallJournal::open(temp.path(), None)?;
            for (seed, run, _seq, _bytes) in &corrupt_event_targets {
                let res = journal.events_for_run_full(*run);
                ensure(res.is_err(), || {
                    format!(
                        "seed {seed} run {run:?}: corrupted on-disk event silently replayed as {res:?}"
                    )
                })?;
            }
            for (seed, run, seq, _bytes) in &corrupt_snap_targets {
                let res = load_snapshot(&journal, *run, *seq);
                ensure(res.is_err(), || {
                    format!(
                        "seed {seed} run {run:?}: corrupted on-disk snapshot silently loaded as {res:?}"
                    )
                })?;
            }
            for ctrl in &healthy_controls {
                verify_run_invariants(&journal, ctrl)?;
            }
        }
    }

    Ok(())
}

/// Invariant 3 (Isolated Fresh-DB Equivalence): 16 deterministic seeds, each
/// in its own `TempDir`, verifying cold-start `NoRecoveryData` followed by
/// exact `recover_full_journal` and `RecoveryFrameSeed` equivalence before and
/// after 3 consecutive close/reopen crash cycles.
#[test]
fn vopr_isolated_fresh_db_recovery_equivalence_across_16_seeds() -> SimResult {
    const BASE_SEED: u64 = 3_000;
    const SEED_COUNT: u64 = 16;

    for offset in 0..SEED_COUNT {
        let seed = BASE_SEED
            .checked_add(offset)
            .ok_or("isolated seed overflow")?;
        let mut rng = rng_for(seed);
        let temp = tempfile::tempdir()?;
        let run = RunId::new(offset.saturating_add(1));
        let mut sim = SimulatedRun::new(seed, run, &mut rng);

        // Cold-start empty DB must return RecoveryError::NoRecoveryData.
        {
            let journal = FjallJournal::open(temp.path(), None)?;
            let mut tracker = ActionReplayTracker::new();
            let empty_res = recover_full_journal(&journal, run, &mut tracker, &[], &[]);
            ensure(
                matches!(empty_res, Err(RecoveryError::NoRecoveryData { run: r }) if r == run),
                || format!("seed {seed}: empty DB expected NoRecoveryData, got {empty_res:?}"),
            )?;
        }

        // 3 consecutive write -> verify-live -> crash -> reopen -> verify-recovered cycles.
        for cycle in 0u8..3u8 {
            let allow_terminal = cycle == 2;
            let live_seed_before_crash = {
                let journal = FjallJournal::open(temp.path(), None)?;
                let count = rng.random_range(2usize..=4usize);
                append_with_mode(&journal, &mut sim, &mut rng, count, allow_terminal)?;

                if cycle == 1
                    && let Some(snapshot) = sim.make_snapshot_at_head()
                {
                    let snap_seq = snapshot.seq.get();
                    journal.put_snapshot(&snapshot)?;
                    sim.snapshot_seq = Some(snap_seq);
                }

                journal.persist_strict()?;
                verify_run_invariants(&journal, &sim)?;
                let live_events = journal.events_for_run_full(run)?;
                recover_runtime_frame_seed_from_events(&live_events)?
            };

            let journal = FjallJournal::open(temp.path(), None)?;
            verify_run_invariants(&journal, &sim)?;
            let recovered_events = journal.events_for_run_full(run)?;
            let recovered_seed = recover_runtime_frame_seed_from_events(&recovered_events)?;
            ensure(recovered_seed == live_seed_before_crash, || {
                format!(
                    "seed {seed} cycle {cycle}: post-reopen RecoveryFrameSeed diverged from pre-crash live state"
                )
            })?;
        }
    }

    Ok(())
}