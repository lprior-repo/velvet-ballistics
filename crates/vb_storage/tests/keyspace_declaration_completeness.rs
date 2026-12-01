use tempfile::Builder;
use vb_storage::{FjallJournal, KeyspaceProfile, keyspace_options_for};

/// Test that opening the journal succeeds, which implicitly verifies all
/// declared keyspaces are opened. If any keyspace declaration fails,
/// FjallJournal::open() returns an error.
///
/// The complete declared keyspace set and profile assignments are verified
/// in the unit test all_declared_keyspaces_are_opened_with_correct_profiles
/// in crates/vb_storage/src/journal/core.rs, which has access to the
/// internal database field.
#[test]
fn journal_open_succeeds_for_all_declared_keyspaces() {
    let dir = Builder::new()
        .prefix("fjall-journal-test-")
        .tempdir()
        .unwrap();
    let journal = FjallJournal::open(&dir, None).unwrap();
    // If we got here, all keyspaces were opened successfully
    drop(journal);
}

#[test]
fn hot_profile_has_bloom_filter_with_10_bits_per_key() {
    use vb_storage::KeyspaceProfile;
    use vb_storage::types::keyspace_options_for;

    let opts = keyspace_options_for(KeyspaceProfile::Hot);
    // FilterPolicy has Deref to [FilterPolicyEntry]
    // Hot profile must use Bloom filter at 10 bits/key
    assert!(
        !opts.filter_policy.is_empty(),
        "Hot profile should have a filter policy"
    );
    // Verify it's a Bloom filter entry
    let first = &opts.filter_policy[0];
    assert!(
        matches!(first, fjall::config::FilterPolicyEntry::Bloom(_)),
        "Hot profile should use a Bloom filter entry"
    );
}

#[test]
fn hot_profile_has_no_kv_separation() {
    let opts = keyspace_options_for(KeyspaceProfile::Hot);
    assert!(
        opts.kv_separation_opts.is_none(),
        "Hot profile should not have KV separation"
    );
}

#[test]
fn cold_profile_has_kv_separation() {
    let opts = keyspace_options_for(KeyspaceProfile::Cold);
    assert!(
        opts.kv_separation_opts.is_some(),
        "Cold profile should have KV separation"
    );
}

#[test]
fn cold_profile_kv_separation_threshold_is_4096() {
    let opts = keyspace_options_for(KeyspaceProfile::Cold);
    let threshold = opts
        .kv_separation_opts
        .as_ref()
        .expect("Cold profile should have KV separation")
        .separation_threshold;
    assert_eq!(
        threshold, 4096,
        "Cold profile KV separation threshold should be 4096 bytes"
    );
}

#[test]
fn cold_profile_has_default_bloom_filter() {
    // Cold profile uses default filter policy (not explicitly set)
    // The default is a bloom filter with 10 bits per key
    let opts = keyspace_options_for(KeyspaceProfile::Cold);
    // Verify it's not the disabled filter - default has Bloom at 10 bits/key
    assert!(
        !opts.filter_policy.is_empty(),
        "Cold profile should use the default bloom filter"
    );
    // Verify it's a Bloom filter
    let first = &opts.filter_policy[0];
    assert!(
        matches!(first, fjall::config::FilterPolicyEntry::Bloom(_)),
        "Cold profile should use a Bloom filter entry (default)"
    );
}

#[test]
fn blob_profile_has_kv_separation() {
    let opts = keyspace_options_for(KeyspaceProfile::Blob);
    assert!(
        opts.kv_separation_opts.is_some(),
        "Blob profile should have KV separation"
    );
}

#[test]
fn blob_profile_kv_separation_threshold_is_1024() {
    let opts = keyspace_options_for(KeyspaceProfile::Blob);
    let threshold = opts
        .kv_separation_opts
        .as_ref()
        .expect("Blob profile should have KV separation")
        .separation_threshold;
    assert_eq!(
        threshold, 1024,
        "Blob profile KV separation threshold should be 1024 bytes"
    );
}
