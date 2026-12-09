//! Upgrade record values: compatibility windows, receipts, name pointers and task status.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod overlap;
mod progress;
mod signpost;
mod voucher;

pub use overlap::*;
pub use progress::*;
pub use signpost::*;
pub use voucher::*;
