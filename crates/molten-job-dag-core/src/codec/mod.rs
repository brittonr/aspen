//! Readers, builders and field checks for the canonical job records.
//!
//! Every reader keeps the job module's own refusal text (`expected <label ...> with arity n`,
//! `expected string for field`, `unsupported job ... schema`, ...), which the shell reported before
//! the extraction and which some receipts embed in their diagnostics.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(crate) mod guards;
mod integers;
mod readers;
pub(crate) mod scan;
pub(crate) mod writers;

pub(crate) use guards::*;
pub(crate) use integers::*;
pub(crate) use readers::*;
pub(crate) use scan::*;
pub(crate) use writers::*;

pub(crate) type PackedValue = molten_preserves_core::model::PackedValue;
