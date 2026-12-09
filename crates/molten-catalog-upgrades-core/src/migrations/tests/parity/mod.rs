//! Canonical refs pinned against the pre-extraction root (`molten` commit 493563368): values the
//! kernel builds (`built`) and receipts it issues (`issued`).

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod built;
mod issued;
