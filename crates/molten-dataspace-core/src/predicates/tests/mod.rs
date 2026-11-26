//! Predicate tests: receipts bind their inputs, validators deny every malformed state, and the
//! bounded Hegel properties hold the transition laws.

use alloc::collections::BTreeSet as OrderedSet;

use molten_preserves_core::model::PackedValue;

use super::*;
use crate::dataspace::RuntimeSnapshot;
use crate::turn::PendingTurn;
use crate::turn::RuntimeObserver;
use crate::value::RuntimeValue;

mod p000;
mod p001;
mod p002;
mod p003;
mod p004;
mod p005;
mod p006;
mod p007;
mod p008;

use p000::*;
