#![allow(missing_docs)]

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use std::hint::black_box;
use vb_core::SlotIdx;
use vb_core::ids::ListId;
use vb_core::ids::RunId;
use vb_runtime::primitives::collect::{CollectPaginationState, CollectStates};

const BENCH_METADATA: &str = "profile=bench;tool=criterion-0.8;durability=mixed;mode=ir;latency=p50-p95-p99-by-criterion;measurement=criterion-timing;external-counters=separate-evidence";

fn metadata(name: &str, fixture_bytes: usize, extra: &str) -> String {
    format!(
        "{name};{BENCH_METADATA};{extra};fixture_bytes={fixture_bytes}",
        name = name,
        fixture_bytes = fixture_bytes
    )
}

fn collect_states_with_n_entries(count: usize) -> CollectStates {
    let mut states = CollectStates::new();
    let mut i = 0usize;
    while i < count {
        let state = CollectPaginationState {
            run_id: RunId::new(u64::try_from(i).unwrap_or(u64::MAX)),
            collector_slot: SlotIdx::new(u16::try_from(i % 256).unwrap_or(0)),
            source: ListId::new(u32::try_from(i).unwrap_or(u32::MAX)),
            current_page: ListId::new(u32::try_from(i).unwrap_or(u32::MAX)),
            cursor: i.saturating_mul(50),
            page_size: 50,
            item_count: 100,
            limit: 100,
            time_limit_ms: None,
            start_millis: 0,
        };
        let _key = (state.run_id, state.collector_slot);
        assert_eq!(states.upsert(state), Ok(()), "unable to seed page");
        i = i.saturating_add(1);
    }
    states
}

fn bench_collect_page(c: &mut Criterion) {
    let mut group = c.benchmark_group("collect_page");

    {
        let fixture_bytes = 100usize;
        group.throughput(Throughput::Bytes(
            u64::try_from(fixture_bytes).unwrap_or(u64::MAX),
        ));
        group.bench_function(
            metadata(
                "collect_page_first_page_small",
                fixture_bytes,
                "fixture=list_100_page_50;surface=collect_first_page",
            ),
            |b| {
                b.iter(|| {
                    let mut states = CollectStates::new();
                    let run_id = RunId::new(1);
                    let slot = SlotIdx::new(0);
                    let state = CollectPaginationState {
                        run_id,
                        collector_slot: slot,
                        source: ListId::new(1),
                        current_page: ListId::new(2),
                        cursor: 0,
                        page_size: 50,
                        item_count: 100,
                        limit: 100,
                        time_limit_ms: None,
                        start_millis: 0,
                    };
                    let result = states.upsert(state);
                    black_box(result.is_ok());
                    let found = states.find(run_id, slot, ListId::new(2));
                    assert!(found.is_some(), "first page state must be findable");
                    assert_eq!(
                        found.as_ref().map(|state| state.cursor),
                        Some(0),
                        "cursor must be 0 on first page"
                    );
                    assert_eq!(
                        found.as_ref().map(|state| state.page_size),
                        Some(50),
                        "page_size must be 50"
                    );
                    black_box(found);
                });
            },
        );
    }

    {
        let fixture_bytes = 100usize;
        group.bench_function(
            metadata(
                "collect_page_second_page",
                fixture_bytes,
                "fixture=list_100_page_50;surface=collect_second_page",
            ),
            |b| {
                b.iter(|| {
                    let mut states = CollectStates::new();
                    let run_id = RunId::new(1);
                    let slot = SlotIdx::new(0);
                    let first_state = CollectPaginationState {
                        run_id,
                        collector_slot: slot,
                        source: ListId::new(1),
                        current_page: ListId::new(2),
                        cursor: 0,
                        page_size: 50,
                        item_count: 100,
                        limit: 100,
                        time_limit_ms: None,
                        start_millis: 0,
                    };
                    assert_eq!(states.upsert(first_state), Ok(()), "unable to seed page");

                    let second_state = CollectPaginationState {
                        run_id,
                        collector_slot: slot,
                        source: ListId::new(1),
                        current_page: ListId::new(3),
                        cursor: 50,
                        page_size: 50,
                        item_count: 100,
                        limit: 100,
                        time_limit_ms: None,
                        start_millis: 0,
                    };
                    let result = states.upsert(second_state);
                    black_box(result.is_ok());

                    let found = states.find(run_id, slot, ListId::new(3));
                    assert!(found.is_some(), "second page state must be findable");
                    assert_eq!(
                        found.as_ref().map(|state| state.cursor),
                        Some(50),
                        "cursor must advance to 50 on second page"
                    );
                    assert_eq!(
                        found.as_ref().map(|state| state.current_page),
                        Some(ListId::new(3)),
                        "current_page must be ListId(3)"
                    );
                    black_box(found);
                });
            },
        );
    }

    {
        let fixture_bytes = 100usize;
        group.bench_function(
            metadata(
                "collect_page_exhausted",
                fixture_bytes,
                "fixture=list_100_page_50;surface=collect_exhausted",
            ),
            |b| {
                b.iter(|| {
                    let mut states = CollectStates::new();
                    let run_id = RunId::new(1);
                    let slot = SlotIdx::new(0);
                    let state = CollectPaginationState {
                        run_id,
                        collector_slot: slot,
                        source: ListId::new(1),
                        current_page: ListId::new(2),
                        cursor: 100,
                        page_size: 50,
                        item_count: 100,
                        limit: 100,
                        time_limit_ms: None,
                        start_millis: 0,
                    };
                    assert_eq!(states.upsert(state), Ok(()), "unable to seed page");

                    states.remove(run_id, slot);

                    let found = states.find(run_id, slot, ListId::new(2));
                    assert!(
                        found.is_none(),
                        "exhausted state must be removed from table"
                    );
                    black_box(found);
                });
            },
        );
    }

    {
        let fixture_bytes = 1000usize;
        group.throughput(Throughput::Bytes(
            u64::try_from(fixture_bytes).unwrap_or(u64::MAX),
        ));
        group.bench_function(
            metadata(
                "collect_page_large_10_pages",
                fixture_bytes,
                "fixture=list_1000_page_100;surface=collect_10_pages",
            ),
            |b| {
                b.iter(|| {
                    let mut states = CollectStates::new();
                    let run_id = RunId::new(1);
                    let slot = SlotIdx::new(0);
                    let mut page = 0u64;
                    let mut cursor = 0usize;
                    while page < 10 {
                        let state = CollectPaginationState {
                            run_id,
                            collector_slot: slot,
                            source: ListId::new(1),
                            current_page: ListId::new(u32::try_from(page).unwrap_or(u32::MAX)),
                            cursor,
                            page_size: 100,
                            item_count: 1000,
                            limit: 1000,
                            time_limit_ms: None,
                            start_millis: 0,
                        };
                        assert_eq!(states.upsert(state), Ok(()), "unable to seed page");
                        cursor = cursor.saturating_add(100);
                        page = page.saturating_add(1);
                    }
                    let final_found = states.find(run_id, slot, ListId::new(9));
                    assert!(final_found.is_some(), "page 9 state must be findable");
                    assert_eq!(
                        final_found.as_ref().map(|state| state.cursor),
                        Some(900),
                        "final cursor must be 900 (10th page start)"
                    );
                    black_box(final_found);
                });
            },
        );
    }

    {
        let fixture_bytes = 100usize;
        group.throughput(Throughput::Elements(100));
        group.bench_function(
            metadata(
                "collect_page_find_existing",
                fixture_bytes,
                "fixture=100_entry_table;surface=collect_find_state",
            ),
            |b| {
                let states = collect_states_with_n_entries(100);
                b.iter(|| {
                    let run_id = RunId::new(50);
                    let slot = SlotIdx::new(u16::try_from(50).unwrap_or(0));
                    let found =
                        states.find(run_id, slot, ListId::new(u32::try_from(50).unwrap_or(0)));
                    assert!(
                        found.is_some(),
                        "entry at (50, slot) must be findable in 100-entry table"
                    );
                    assert_eq!(
                        found.as_ref().map(|state| state.cursor),
                        Some(50 * 50),
                        "cursor must equal run_id * 50"
                    );
                    black_box(found);
                });
            },
        );
    }

    group.finish();
}

criterion_group!(benches, bench_collect_page);
criterion_main!(benches);
