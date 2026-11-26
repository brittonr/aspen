//! Chain indexing and segment verification: the backward walk, its diagnostics and the receipts
//! that record them.

pub mod audit;
pub mod diagnose;
pub mod traversal;

use super::*;
