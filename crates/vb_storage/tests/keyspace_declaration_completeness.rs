use vb_storage::{FjallJournal, KeyspaceProfile, keyspace_options_for};
use tempfile::Builder;

/// Test that opening the journal succeeds, which implicitly verifies all
/// declared keyspaces are opened. If any keyspace declaration fails,
/// FjallJournal::open() returns an error.
#[test]
fn journal_open_succeeds_for_all_declared_keyspaces() {
    let dir = Builder::new().prefix("fjall-journal-test-").tempdir().unwrap();
    let journal = FjallJournal::open(&dir, None).unwrap();
    // If we got here, all keyspaces were opened successfully
    drop(journal);
}

#[test]
fn hot_profile_has_bloom_filter() {
    let opts = keyspace_options_for(KeyspaceProfile::Hot);
    // FilterPolicy has Deref to [FilterPolicyEntry], check if any entry is Bloom
    let has_bloom = !opts.filter_policy.iter().all(|e| matches!(e, fjall::config::FilterPolicyEntry::None));
    assert!(
        has_bloom,
        "Hot profile should have at least one bloom filter entry"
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
fn cold_profile_has_default_filter() {
    // Cold profile uses default filter policy (not explicitly set)
    // The default is a bloom filter with 10 bits per key
    let opts = keyspace_options_for(KeyspaceProfile::Cold);
    // Verify it's not the disabled filter
    let has_bloom = !opts.filter_policy.iter().all(|e| matches!(e, fjall::config::FilterPolicyEntry::None));
    assert!(
        has_bloom,
        "Cold profile should use the default bloom filter"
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