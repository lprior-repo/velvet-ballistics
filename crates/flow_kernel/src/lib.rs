//! Certificate kernel for Flowlang 1.6 (spec: "Certificates", "The logic", "Determinism").
//!
//! It reads the bytes of an SMT-LIB script and a certificate and answers yes or no using exact
//! integer arithmetic. It never searches, never runs Z3 and shares no code with `flowlang`.
//! It also holds the second, independent implementation of the text and float decisions.
#![forbid(unsafe_code)]
