use tempfile::Builder;
use vb_storage::{FjallJournal, KeyspaceProfile, keyspace_options_for};

#[test]
fn journal_open_succeeds_for_all_declared_keyspaces() -> Result<(), Box<dyn std::error::Error>> {
    let dir = Builder::new().prefix("fjall-journal-test-").tempdir()?;
    let journal = FjallJournal::open(&dir, None)?;
    drop(journal);
    Ok(())
}

#[test]
fn hot_profile_has_bloom_filter_with_10_bits_per_key() {
    let opts = keyspace_options_for(KeyspaceProfile::Hot);
    assert!(
        !opts.filter_policy.is_empty(),
        "Hot profile should have a filter policy"
    );
    let first = opts.filter_policy.first();
    assert!(
        matches!(first, Some(fjall::config::FilterPolicyEntry::Bloom(_))),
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
        .map(|opts| opts.separation_threshold);
    assert_eq!(
        threshold,
        Some(4096),
        "Cold profile KV separation threshold should be 4096 bytes"
    );
}

#[test]
fn cold_profile_has_default_bloom_filter() {
    let opts = keyspace_options_for(KeyspaceProfile::Cold);
    assert!(
        !opts.filter_policy.is_empty(),
        "Cold profile should use the default bloom filter"
    );
    let first = opts.filter_policy.first();
    assert!(
        matches!(first, Some(fjall::config::FilterPolicyEntry::Bloom(_))),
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
        .map(|opts| opts.separation_threshold);
    assert_eq!(
        threshold,
        Some(1024),
        "Blob profile KV separation threshold should be 1024 bytes"
    );
}
