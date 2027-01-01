#![feature(register_tool)]
#![register_tool(octet)]
#![forbid(unsafe_code)]

//! Read-only live observability terminal UI and offline deterministic time-travel debugger for
//! Aspen (`cluster top`, `dataspace watch`, `actor inspect`, and `trace debug`).
//!
//! All views are strictly diagnostic and read-only: they never override canonical deny receipts
//! or exercise mutation authority. Exact replay in [`views::timetravel::TraceDebugView`] is backed
//! by [`molten_core::fabric_observability::TimeTravelSession`] and refuses `DiagnosticRedacted` or
//! evicted-watermark capsules fail-closed.
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]

pub mod canvas;
pub mod shell;
pub mod views;

/// Explicit non-authority banner rendered across all read-only diagnostic TUI views.
pub const READ_ONLY_DIAGNOSTIC_BANNER: &str = "READ-ONLY DIAGNOSTIC VIEW (NO MUTATION AUTHORITY)";
