//! Deterministic replay fixture, effect-log validation, freshness,
//! divergence explanation, coverage matrix, rollup, and evidence indexing for Aspen.

#![feature(register_tool)]
#![register_tool(octet)]
#![forbid(unsafe_code)]

#[path = "records/catalog.rs"]
mod catalog;
#[path = "analysis/diagnostics.rs"]
mod diagnostics;
#[path = "records/effectlog.rs"]
mod effectlog;
#[path = "records/fields.rs"]
mod fields;
#[path = "records/prefix.rs"]
mod head;
#[path = "journal.rs"]
mod history;
mod isolate;
#[path = "analysis/mismatch.rs"]
mod mismatch;
#[path = "analysis/explain.rs"]
mod narrative;
#[path = "analysis/freshness.rs"]
mod recency;
#[path = "records/parts.rs"]
mod segments;
#[path = "fixture.rs"]
mod specimen;
#[path = "analysis/coverage.rs"]
mod table;
pub mod quarantine {
    pub use crate::isolate::*;
}
#[path = "analysis/aggregate.rs"]
mod aggregate;
#[path = "wal_quarantine/mod.rs"]
mod badlog;
mod lineage;
#[path = "summary.rs"]
mod overview;
#[path = "records/receipts.rs"]
mod receipts;
mod types;

use self::aggregate::*;
pub use self::catalog::*;
use self::diagnostics::*;
pub use self::effectlog::*;
use self::fields::*;
use self::head::*;
use self::history::*;
pub use self::isolate::*;
pub use self::lineage::*;
use self::mismatch::*;
pub use self::narrative::*;
pub use self::overview::*;
pub use self::receipts::*;
pub use self::recency::*;
use self::segments::*;
pub use self::specimen::*;
pub use self::table::*;
pub use self::types::*;

#[cfg(test)]
mod tests;
