//! Named Continuity & Workspace snapshot retention holds and canonical Mantle CAS GC-root
//! coordination (`#![no_std]` + `alloc`).
//!
//! Every retention hold binds an explicit finite TTL/epoch bound evaluated against injected
//! logical time so Mantle CAS GC roots cannot leak unboundedly, and releasing an active hold
//! requires affirmative retention authority evidence plus an exact active hold reference.

mod codec;
mod journal;
mod model;
mod permit;
#[cfg(test)]
mod tests;

pub use self::codec::*;
pub use self::journal::*;
pub use self::model::*;
pub use self::permit::*;
