#[path = "identity/checks.rs"]
mod checks;
#[path = "identity/lifecycle.rs"]
mod lifecycle;
#[path = "parts/identity/p001/body.rs"]
mod outcomes;
#[path = "parts/identity/p004/body.rs"]
mod storage;
#[path = "identity/types.rs"]
mod types;

use self::checks::*;
pub use self::lifecycle::*;
pub use self::outcomes::*;
pub use self::storage::*;
pub use self::types::*;
