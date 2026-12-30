//! Capability-rooted Prolly semantic-state map shell.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        tigerstyle::path_segment_repetition,
        reason = "the shell keeps application ports, Redb adapter types, and canonical record names explicit"
    )
)]

#[path = "cutoff/mod.rs"]
pub mod early_cutoff;
#[cfg(feature = "marble-object-store")]
mod marble;
mod ports;
mod records;
mod selection;
mod service;
mod store;
mod storeretention;
mod storesession;

pub use early_cutoff::*;
#[cfg(feature = "marble-object-store")]
pub use marble::*;
pub use ports::*;
pub use records::*;
pub use selection::*;
pub use service::*;
pub use store::*;

#[cfg(test)]
mod tests;
