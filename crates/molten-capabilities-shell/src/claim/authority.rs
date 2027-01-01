#[path = "authority/ops.rs"]
mod ops;
#[path = "authority/types.rs"]
mod types;

pub use self::ops::*;
pub use self::types::*;

#[cfg(test)]
#[path = "authority/binding/tests.rs"]
mod binding;
#[cfg(test)]
#[path = "authority/tests.rs"]
mod tests;
