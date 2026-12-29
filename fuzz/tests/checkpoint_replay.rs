#[test]
fn restores_a_pause_and_replays_after_damage() {
    // (cut, end): (1,1), (2,2), (1,2), (2,3), (1,3), (2,3).
    for seed in [0, 1, 2, 3, 4, 255] {
        fuzz_lib::fuzz_checkpoint_replay(&[seed, 1, 2, 3]);
    }
}

#[test]
fn checkpoint_smoke_at_list_bounds() {
    fuzz_lib::fuzz_checkpoint_replay(&[]);
    fuzz_lib::fuzz_checkpoint_replay(&[4, 0]);
    fuzz_lib::fuzz_checkpoint_replay(&[3, 255, 0, 255, 0, 255, 0]);
    fuzz_lib::fuzz_checkpoint_replay(&[255; 512]);
}
