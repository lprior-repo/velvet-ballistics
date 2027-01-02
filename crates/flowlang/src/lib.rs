//! Flowlang 1.6. The specification is `docs/flowlang/spec.md`.
#![forbid(unsafe_code)]

/// Syntax tree shared by every phase.
pub mod ast;
/// Findings and diagnostic codes.
pub mod diag;
/// Semantic types: the lattice.
pub mod ty;
/// Runtime values, logical size and the canonical encoding `W`.
pub mod value;

/// Phase 6: plan, evidence and artifact.
pub mod artifact;
/// Phase 4: authority.
pub mod authority;
/// Built-in function signatures and implementations.
pub mod builtins;
/// Command line.
pub mod cli;
/// Host contract.
pub mod contract;
/// Phase 3: data.
pub mod data;
/// Pure, total evaluator.
pub mod eval;
/// `flow explain`.
pub mod explain;
/// Canonical form.
pub mod format;
/// JSON decoding and encoding.
pub mod json;
/// Patterns as automata.
pub mod pattern;
/// Phase 5: goals, scripts, solver and certificates.
pub mod proof;
/// Deterministic simulator and reference interpreter.
pub mod sim;
/// Phase 2: structure and density.
pub mod structure;
/// Phase 0 and 1: framing, limits, comments, lexer, loose parser.
pub mod syntax;
/// Typed program, shared by phases 3 to 6.
pub mod typed;
