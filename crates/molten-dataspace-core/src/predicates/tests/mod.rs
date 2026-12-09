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
#[path = "vat/p003.rs"]
mod p003;
#[path = "vat/p004.rs"]
mod p004;
mod p005;
mod p006;
mod p007;
#[path = "vat/p008.rs"]
mod p008;

use p000::*;
