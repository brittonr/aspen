//! Records that keep their canonical value are generic over its representation `V`, so a shell can
//! hold the same record with its own value type. `try_map_value` converts only the value and moves
//! every other field.

/// Implements `try_map_value` for a record whose only `V`-typed field is `value`. Crate-private:
/// `lib.rs` mounts this module with `#[macro_use]` before every module that calls it.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
macro_rules! value_carrier {
    ($record:ident { $($field:ident),+ $(,)? }) => {
        impl<V> $record<V> {
            /// The same record with its canonical value converted by `convert`.
            pub fn try_map_value<W, E>(
                self,
                convert: impl FnOnce(V) -> core::result::Result<W, E>,
            ) -> core::result::Result<$record<W>, E> {
                Ok($record {
                    value: convert(self.value)?,
                    $($field: self.$field),+
                })
            }
        }
    };
}
