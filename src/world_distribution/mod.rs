#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        reason = "world distribution shell adapters keep generic mechanism boundaries and effect order explicit"
    )
)]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::path_segment_repetition,
        reason = "world distribution protocol names remain explicit at the product boundary"
    )
)]

mod bridge;
#[path = "sync/catalog.rs"]
mod catalog;
mod claims;
mod records;
mod retention;
#[path = "sync/service.rs"]
mod service;
mod status;

pub use bridge::*;
pub use catalog::*;
pub use claims::*;
pub use records::*;
pub use retention::*;
pub use service::*;
pub use status::*;

#[cfg(test)]
mod tests;
