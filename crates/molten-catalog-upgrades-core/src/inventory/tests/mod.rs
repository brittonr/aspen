//! Catalog kernel tests: values and identities pinned to the pre-extraction parity capture
//! (commit `493563368`), classification labels, filter matching, and agent console routing.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod console;
mod fixtures;
mod lookups;
mod matching;
mod probes;
mod queries;
