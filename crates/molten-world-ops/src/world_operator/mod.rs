//! Preview-first shell composition for Molten world operations.
//!
//! Each registered handler delegates one operation kind to its existing owner.
//! The workflow shell orders those handlers and links their records. It does
//! not reimplement component domain decisions.

mod ports;
mod records;
mod service;

pub use ports::*;
pub use records::*;
pub use service::*;

#[cfg(test)]
mod tests;
