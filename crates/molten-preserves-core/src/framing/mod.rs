//! Kamacite canonical Preserves v2 (`kamacite-preserves-packed-canonical-v2`) `vein_envelope`
//! framing, strict lowercase 64-hex BLAKE3 digest validation, and domain-separated hashing.
//!
//! Pure `#![no_std]` + `alloc`: guarantees bit-identical canonical Preserves binary output and
//! BLAKE3 identity across Rust, Steel Scheme, and Nickel while failing closed on non-canonical
//! ordering, trailing bytes, uppercase hex, or duplicate `b3:b3:` / `blake3:` prefixes.
// r[impl molten.preserves.kamacite_envelope_canonical_v2]

mod checksum;
mod wire;

pub use self::checksum::*;
pub use self::wire::*;
