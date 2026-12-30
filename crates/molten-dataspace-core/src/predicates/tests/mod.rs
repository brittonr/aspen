//! Predicate tests: receipts bind their inputs, validators deny every malformed state, and the
//! bounded Hegel properties hold the transition laws.

use alloc::collections::*;

use molten_preserves_core::model::*;

use super::*;
use crate::dataspace::*;
use crate::datum::*;
use crate::journal::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

mod p000;
mod p001;
mod p002;
mod p003;
mod p004;
#[path = "suite/p005.rs"]
mod p005;
#[path = "suite/p006.rs"]
mod p006;
#[path = "suite/p007.rs"]
mod p007;
#[path = "suite/p008.rs"]
mod p008;

use p000::*;
