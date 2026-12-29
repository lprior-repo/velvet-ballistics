#[test]
fn restores_a_pause_and_replays_after_damage() {
    for seed in [0, 1, 2, 255] {
        fuzz_lib::fuzz_checkpoint_replay(&[seed, 1, 2, 3]);
    }
}
