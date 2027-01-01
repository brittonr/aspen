//! Dataspace shell. The dataspace state machine lives in the `no_std` dataspace kernel; this module
//! keeps its public paths and the `std` pieces: the bounded cache shell, routing traces and the
//! Syndicate reference harness.

pub mod cache;

mod routing;
mod syndicate;

pub(crate) mod api {
    pub use molten_dataspace_core::dataspace::*;

    pub use super::routing::*;
    pub use super::syndicate::*;
}

pub use api::*;

#[cfg(test)]
mod tests;
