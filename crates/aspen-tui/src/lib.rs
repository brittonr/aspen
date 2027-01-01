#![feature(register_tool)]
#![register_tool(octet)]
#![forbid(unsafe_code)]

//! Read-only live observability terminal UI and offline deterministic time-travel debugger for
//! Aspen (`cluster top`, `dataspace watch`, `actor inspect`, and `trace debug`).
//!
//! All views are strictly diagnostic and read-only: they never override canonical deny receipts
//! or exercise mutation authority. Exact replay in [`TraceDebugView`] is backed by
//! [`molten_core::fabric_observability::TimeTravelSession`] and refuses `DiagnosticRedacted` or
//! evicted-watermark capsules fail-closed.
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]

pub mod canvas;
pub mod shell;
pub mod views;

pub use canvas::Cell;
pub use canvas::CellStyle;
pub use canvas::ColorTone;
pub use canvas::MAX_SCREEN_HEIGHT;
pub use canvas::MAX_SCREEN_WIDTH;
pub use canvas::ScreenBuffer;
pub use shell::ActiveView;
pub use shell::TerminalApp;
pub use views::entity::ActorInspectView;
pub use views::entity::ActorSnapshot;
pub use views::feed::DataspaceWatchView;
pub use views::feed::StreamStatus;
pub use views::timetravel::DebugCommand;
pub use views::timetravel::DebugFeedback;
pub use views::timetravel::TraceDebugView;
pub use views::timetravel::map_debug_key_event;
pub use views::vitals::ClusterTopView;

/// Explicit non-authority banner rendered across all read-only diagnostic TUI views.
pub const READ_ONLY_DIAGNOSTIC_BANNER: &str = "READ-ONLY DIAGNOSTIC VIEW (NO MUTATION AUTHORITY)";
