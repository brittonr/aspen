mod ops;
mod types;
mod vocab;

pub use self::ops::*;
pub use self::types::*;
pub use self::vocab::*;

pub(super) const MAX_SEARCH_MATCHES: usize = 4_096;
const _: () = assert!(MAX_SEARCH_MATCHES > 0);
