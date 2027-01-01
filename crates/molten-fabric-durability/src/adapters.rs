// r[impl molten.modularity.fabric_boundary.adapters]

use redb::ReadableDatabase;
use redb::ReadableTable;

use super::*;

mod codec;
mod store;

pub use self::codec::*;
pub use self::store::*;
