//! Testing-hardening receipts: boundary coverage, the evidence matrix, CI test runs, tamper
//! matrices, Hegel counterexamples, replay smoke, nextest profile partitions and CLI
//! receipt-first gates. Every receipt is evidence only; rendered output is a diagnostic view.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod encode;
mod gates;
mod mapping;
mod model;
mod profiles;
mod receipts;
mod vocabulary;

pub use gates::*;
pub use model::*;
pub use profiles::build_nextest_profile_matrix;
pub use profiles::catalog::*;
pub use receipts::build_cli_receipt_first_gate;
pub use receipts::build_hegel_counterexample_fixture;
pub use receipts::build_hegel_promotion_record;
pub use receipts::build_tamper_matrix;
pub use receipts::junit::*;
pub use receipts::rerun::*;
pub use vocabulary::*;

#[cfg(test)]
mod tests;
