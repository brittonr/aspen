#[path = "identity/checks.rs"]
mod checks;
#[path = "identity/lifecycle.rs"]
mod lifecycle;
#[path = "identity/outcomes.rs"]
mod outcomes;
#[path = "identity/storage.rs"]
pub(crate) mod storage;
#[path = "identity/types.rs"]
mod types;

use self::checks::*;
pub use self::lifecycle::*;
pub use self::outcomes::*;
pub use self::storage::*;
pub use self::types::*;
