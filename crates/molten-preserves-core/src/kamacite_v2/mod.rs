//! Kamacite canonical Preserves v2 (`kamacite-preserves-packed-canonical-v2`) `vein_envelope`
//! framing, strict lowercase 64-hex BLAKE3 digest validation, and domain-separated hashing.
//!
//! Pure `#![no_std]` + `alloc`: guarantees bit-identical canonical Preserves binary output and
//! BLAKE3 identity across Rust, Steel Scheme, and Nickel while failing closed on non-canonical
//! ordering, trailing bytes, uppercase hex, or duplicate `b3:b3:` / `blake3:` prefixes.
// r[impl molten.preserves.kamacite_envelope_canonical_v2]

mod digest;
mod envelope;

pub use self::digest::B3_SHORT_PREFIX;
pub use self::digest::BLAKE3_HEX_LEN;
pub use self::digest::BLAKE3_LONG_PREFIX;
pub use self::digest::CanonicalBlake3Hex;
pub use self::digest::CanonicalDigestError;
pub use self::digest::DigestPrefixPolicy;
pub use self::digest::constant_time_eq;
pub use self::digest::domain_blake3_bytes;
pub use self::digest::domain_blake3_hex;
pub use self::digest::domain_preserves_digest;
pub use self::digest::keyed_domain_mac;
pub use self::digest::validate_blake3_hex_with_policy;
pub use self::envelope::KAMACITE_PRESERVES_FORMAT_V2;
pub use self::envelope::MAX_VEIN_ENVELOPE_BYTES;
pub use self::envelope::VEIN_ENVELOPE_DIGEST_DOMAIN;
pub use self::envelope::VEIN_ENVELOPE_RECORD_LABEL;
pub use self::envelope::VeinEnvelope;
pub use self::envelope::VeinEnvelopeError;
