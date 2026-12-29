mod encoding;
mod records;

pub use self::encoding::TransportHostDescriptor;
use self::encoding::*;
#[cfg(any(test, feature = "test-fixtures"))]
pub(crate) use self::records::fixture_profile;
pub use self::records::*;
use super::*;
