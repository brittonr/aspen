//! World promotion, signed current-facts authority grants, atomic Redb outbox storage, and
//! effect-release dispatch.

#![forbid(unsafe_code)]
#![feature(register_tool)]
#![register_tool(tigerstyle)]
#![allow(
    tigerstyle::non_trait_imports,
    reason = "world promotion shell adapters keep transaction and dispatch effects explicit"
)]
#![allow(
    tigerstyle::path_segment_repetition,
    reason = "world promotion protocol names remain explicit at the product boundary"
)]

mod current;
mod material;
mod operator;
mod ports;
mod receipts;
mod records;
mod recovery;
mod service;
mod store;

pub use current::*;
pub use material::*;
pub use operator::*;
pub use ports::*;
pub use receipts::*;
pub use records::*;
pub use recovery::*;
pub use service::*;
pub use store::*;

#[cfg(test)]
mod currenttests;

#[cfg(test)]
mod tests;
