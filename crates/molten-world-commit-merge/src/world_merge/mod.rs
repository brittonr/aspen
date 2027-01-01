#![allow(
    tigerstyle::path_segment_repetition,
    reason = "world-merge protocol names remain explicit at the product boundary"
)]

mod ports;
mod records;
mod service;

pub use ports::*;
pub use records::*;
pub use service::*;

#[cfg(test)]
mod tests;
