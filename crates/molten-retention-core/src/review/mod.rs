//! Candidate explanation, bundle, disclosure, and verification decisions.
//!
//! The shell keeps every file operation (bundle layout, artifact export, materialization
//! receipts, artifact file scans); these modules build and read the canonical records and make
//! the pure decisions over the values the shell read.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod attest;
mod canvass;
pub mod disclosure;
pub mod manifest;
pub mod scrub;
pub mod survey;
