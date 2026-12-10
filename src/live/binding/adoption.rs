#[rustfmt::skip]
#[path = "../../parts/live_binding_adoption/p000/body.rs"]
mod core;

pub use self::core::*;

#[cfg(test)]
#[path = "adoption/tests.rs"]
mod tests;
