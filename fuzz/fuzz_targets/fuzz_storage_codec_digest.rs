#![no_main]

use libfuzzer_sys::fuzz_target;
use vb_storage::JournalError;

fuzz_target!(|data: &[u8]| {
    let hash: [u8; 32] = blake3::hash(data).into();

    if hash != [0u8; 32] {
        assert_payload_digest_mismatch(vb_storage::verify_digest_match(data, [0u8; 32]));
    }

    assert_payload_digest_mismatch(vb_storage::verify_digest_match(&[], [0u8; 32]));

    let result = vb_storage::verify_digest_match(data, hash);
    assert!(
        result.is_ok(),
        "verify_digest_match(data, blake3::hash(data)) must succeed"
    );

    let mut corrupted_hash = hash;
    let bit_index = data.first().copied().unwrap_or(0) & 0x07;
    let byte_index = usize::from(data.get(1).copied().unwrap_or(0) & 0x1F);
    let mask = match 1u8.checked_shl(u32::from(bit_index)) {
        Some(value) => value,
        None => return,
    };
    let byte = match corrupted_hash.get_mut(byte_index) {
        Some(value) => value,
        None => return,
    };
    *byte ^= mask;
    assert_payload_digest_mismatch(vb_storage::verify_digest_match(data, corrupted_hash));
});

fn assert_payload_digest_mismatch(result: Result<(), JournalError>) {
    assert!(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        "digest mismatch must return JournalError::PayloadDigestMismatch"
    );
}
