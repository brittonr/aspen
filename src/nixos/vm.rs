#[path = "vm/checks.rs"]
mod checks;
#[path = "vm/faults.rs"]
mod faults;
#[path = "vm/records.rs"]
mod records;
#[path = "vm/validation.rs"]
mod validation;

use self::checks::*;
pub use self::faults::*;
pub use self::records::*;
pub use self::validation::*;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
