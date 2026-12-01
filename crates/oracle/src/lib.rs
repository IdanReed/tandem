//! Differential oracle (PLAN.md §6, tier T4): `habits-domain` versus upstream
//! uhabits-core running in a JVM (`tools/oracle-kotlin`).
//!
//! - [`schema`]: the harness's JSON, as serde types.
//! - [`strategy`]: proptest strategies for realistic scenarios.
//! - [`harness`]: the harness process (JSON Lines over stdin/stdout).
//! - [`implementation`]: the [`Implementation`] trait, the placeholder
//!   [`Stub`] and the harness-backed self oracle.
//! - [`domain`]: the trait implemented by `habits-domain` + `habits-io`, the
//!   default implementation.
//! - [`compare`]: comparison rules and readable difference reports.
//! - [`corpus`]: committed cases under `fixtures/oracle/`, replayed by T1.
//! - [`shrink`] and [`runner`]: minimisation, `gen-corpus` and `diff`.
//!
//! See `docs/oracle.md`.

pub mod compare;
pub mod corpus;
pub mod dates;
pub mod domain;
pub mod harness;
pub mod implementation;
pub mod runner;
pub mod schema;
pub mod shrink;
pub mod strategy;

pub use implementation::{Implementation, Stub, Unimplemented, default_impl};
