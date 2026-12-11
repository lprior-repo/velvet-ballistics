// vb-qi37.7.3 Benchmarks — Symbol Bounds & Resource Contract Validation
// Criterion benchmarks for validate_gate_08 and validate_resource_contract hot paths.

use criterion::{Criterion, Throughput};
use vb_core::engine::validate_resource_contract;
use vb_core::ids::{SlotIdx, StepIdx, SymbolId};
use vb_core::workflow::{AccessorProgram, CompiledNodeKind, PathSegment, ResourceContract, WorkflowParts, node,};
use vb_validate::gates::validate_gate_08_accessor_path_segments;

// ---------------------------------------------------------------------------
// Helper: minimal WorkflowParts factory
// ---------------------------------------------------------------------------

fn make_parts(
    slot_count: u16,
    symbols_count: u32,
    accessors: Vec<AccessorProgram>,
) -> WorkflowParts {
    WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("bench"),
        digest: vb_core::ids::WorkflowDigest::from_bytes([0u8; 32]),
        nodes: Box::new([node(StepIdx::new(0), CompiledNodeKind::Finish { result: SlotIdx::new(0), }, None, None)]),
        expressions: Box::new([]),
        accessors: accessors.into_boxed_slice(),
        constants: Box::new([]),
        slot_count,
        symbols_count,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    }
}

fn accessor(root: u16, path: Vec<PathSegment>) -> AccessorProgram {
    AccessorProgram {
        root: SlotIdx::new(root),
        path: path.into_boxed_slice(),
    }
}

// ---------------------------------------------------------------------------
// BM-01: validate_gate_08 — empty accessors (baseline)
// ---------------------------------------------------------------------------

pub fn bench_gate_08_empty_accessors(c: &mut Criterion) {
    let parts = make_parts(1, 0, vec![]);
    let mut group = c.benchmark_group("validate_gate_08/empty_accessors");
    group.throughput(Throughput::Elements(1));
    group.bench_function("validate_gate_08", |b| {
        b.iter(|| validate_gate_08_accessor_path_segments(&parts))
    });
    group.finish();
}

// ---------------------------------------------------------------------------
// BM-02: validate_gate_08 — single valid field segment
// ---------------------------------------------------------------------------

pub fn bench_gate_08_single_field_segment(c: &mut Criterion) {
    let parts = make_parts(
        1,
        10,
        vec![accessor(0, vec![PathSegment::Field(SymbolId::new(5))])],
    );
    let mut group = c.benchmark_group("validate_gate_08/single_field_segment");
    group.throughput(Throughput::Elements(1));
    group.bench_function("validate_gate_08", |b| {
        b.iter(|| validate_gate_08_accessor_path_segments(&parts))
    });
}

// ---------------------------------------------------------------------------
// BM-03: validate_gate_08 — multiple field segments (at boundary)
// ---------------------------------------------------------------------------

pub fn bench_gate_08_multiple_field_segments(c: &mut Criterion) {
    let parts = make_parts(
        1,
        10,
        vec![accessor(
            0,
            vec![
                PathSegment::Field(SymbolId::new(0)),
                PathSegment::Field(SymbolId::new(5)),
                PathSegment::Field(SymbolId::new(9)),
            ],
        )],
    );
    let mut group = c.benchmark_group("validate_gate_08/multiple_field_segments");
    group.throughput(Throughput::Elements(1));
    group.bench_function("validate_gate_08", |b| {
        b.iter(|| validate_gate_08_accessor_path_segments(&parts))
    });
}

// ---------------------------------------------------------------------------
// BM-04: validate_gate_08 — many accessors (10 accessors)
// ---------------------------------------------------------------------------

pub fn bench_gate_08_many_accessors(c: &mut Criterion) {
    let accessors: Vec<_> = (0u16..10)
        .map(|i| {
            accessor(
                i.rem_euclid(5),
                vec![PathSegment::Field(SymbolId::new(u32::from(i.rem_euclid(10))))],
            )
        })
        .collect();
    let parts = make_parts(5, 10, accessors);
    let mut group = c.benchmark_group("validate_gate_08/many_accessors");
    group.throughput(Throughput::Elements(10));
    group.bench_function("validate_gate_08", |b| {
        b.iter(|| validate_gate_08_accessor_path_segments(&parts))
    });
}

// ---------------------------------------------------------------------------
// BM-05: validate_resource_contract — within bounds (DEFAULT contract)
// ---------------------------------------------------------------------------

pub fn bench_resource_contract_within_bounds(c: &mut Criterion) {
    let parts = make_parts(1, 0, vec![]);
    // Default contract is within all bounds
    let mut group = c.benchmark_group("validate_resource_contract/within_bounds");
    group.throughput(Throughput::Elements(1));
    group.bench_function("validate_resource_contract", |b| {
        b.iter(|| validate_resource_contract(&parts))
    });
}

// ---------------------------------------------------------------------------
// BM-06: validate_resource_contract — max_steps at hard limit
// ---------------------------------------------------------------------------

pub fn bench_resource_contract_max_steps_at_limit(c: &mut Criterion) {
    let mut parts = make_parts(1, 0, vec![]);
    parts.resource_contract.max_steps = u16::try_from(vb_core::limits::MAX_STEPS_PER_WORKFLOW).unwrap_or(u16::MAX);
    let mut group = c.benchmark_group("validate_resource_contract/max_steps_at_limit");
    group.throughput(Throughput::Elements(1));
    group.bench_function("validate_resource_contract", |b| {
        b.iter(|| validate_resource_contract(&parts))
    });
}

// ---------------------------------------------------------------------------
// BM-07: validate_resource_contract — all fields at limit
// ---------------------------------------------------------------------------

pub fn bench_resource_contract_all_at_limit(c: &mut Criterion) {
    let mut parts = make_parts(1, 0, vec![]);
    parts.resource_contract = ResourceContract {
        max_steps: u16::try_from(vb_core::limits::MAX_STEPS_PER_WORKFLOW).unwrap_or(u16::MAX),
        max_slots: u16::try_from(vb_core::limits::MAX_SLOTS_PER_WORKFLOW).unwrap_or(u16::MAX),
        max_constants: u16::try_from(vb_core::limits::MAX_CONSTANTS).unwrap_or(u16::MAX),
        max_accessors: u16::try_from(vb_core::limits::MAX_ACCESSORS).unwrap_or(u16::MAX),
        max_expressions: u16::try_from(vb_core::limits::MAX_EXPRESSIONS).unwrap_or(u16::MAX),
        max_expr_stack: vb_core::limits::MAX_EXPRESSION_STACK,
        ..ResourceContract::DEFAULT
    };
    let mut group = c.benchmark_group("validate_resource_contract/all_at_limit");
    group.throughput(Throughput::Elements(1));
    group.bench_function("validate_resource_contract", |b| {
        b.iter(|| validate_resource_contract(&parts))
    });
}
