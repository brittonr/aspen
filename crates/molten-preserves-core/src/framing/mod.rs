//! Kamacite canonical Preserves v2 (`kamacite-preserves-packed-canonical-v2`) `vein_envelope`
//! framing, strict lowercase 64-hex BLAKE3 digest validation, and domain-separated hashing.
//!
//! Pure `#![no_std]` + `alloc`: guarantees bit-identical canonical Preserves binary output and
//! BLAKE3 identity across Rust, Steel Scheme, and Nickel while failing closed on non-canonical
//! ordering, trailing bytes, uppercase hex, or duplicate `b3:b3:` / `blake3:` prefixes.
// r[impl molten.preserves.kamacite_envelope_canonical_v2]

mod checksum;
mod wire;

pub use self::checksum::B3_SHORT_PREFIX;
pub use self::checksum::BLAKE3_HEX_LEN;
pub use self::checksum::BLAKE3_LONG_PREFIX;
pub use self::checksum::CanonicalBlake3Hex;
pub use self::checksum::CanonicalDigestError;
pub use self::checksum::DigestPrefixPolicy;
pub use self::checksum::constant_time_eq;
pub use self::checksum::domain_blake3_bytes;
pub use self::checksum::domain_blake3_hex;
pub use self::checksum::domain_preserves_digest;
pub use self::checksum::keyed_domain_mac;
pub use self::checksum::validate_blake3_hex_with_policy;
pub use self::wire::KAMACITE_PRESERVES_FORMAT_V2;
pub use self::wire::MAX_VEIN_ENVELOPE_BYTES;
pub use self::wire::VEIN_ENVELOPE_DIGEST_DOMAIN;
pub use self::wire::VEIN_ENVELOPE_RECORD_LABEL;
pub use self::wire::VeinEnvelope;
pub use self::wire::VeinEnvelopeError;
