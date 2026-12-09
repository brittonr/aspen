//! Chain indexing and segment verification: the backward walk, its diagnostics and the receipts
//! that record them.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod audit;
pub mod diagnose;
pub mod traversal;

use super::*;
