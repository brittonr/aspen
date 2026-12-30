//! Zero-Nix Mantle Fleet TCB source-binding admission (`molten-node-source-trust-v2-mantle`).
//!
//! Pure Rust, fail-closed, zero `nix` subprocesses, zero network access.
//!
//! Security model and explicit non-claims:
//! - Operator Ed25519 public keys MUST be pinned outside the mutable `source-gate-trust.json`
//!   (explicit allowlist, `MOLTEN_TRUSTED_SOURCE_GATE_PUBKEYS`, or
//!   `/etc/molten/trusted-source-gate-pubkeys.json`). Self-signed unpinned keys fail closed.
//! - Every pinned `.npkg` bundle listed in `fleet-tcb-pins.json` is opened via `O_NOFOLLOW` inside
//!   `fleet_tcb_ca_dir`, verified against its pinned BLAKE3 digest, and structurally validated
//!   against the real 576-byte `.npkg v3` container layout (`NPKG\x03\x00\x00\x00`, version `3`,
//!   `ext_hdr_blake3`, `header_blake3`, `NPTB\x01\x00\x00\x00` proof table + `proof_table_blake3`,
//!   and every 256-byte entry's non-overlapping `NLD1` v1 proof blob + `proof_blake3`).
//! - Honest non-claims: `nld1_cic_replayed: false`, `lms_signature_verified: false` (this gate
//!   performs operator-pinned Ed25519 + BLAKE3 + structural `.npkg v3` admission, not Lean CIC
//!   proof replay or LMS signature verification).

mod admission;
mod keys;
mod npkg;
mod pins;
mod types;
mod validate;

pub use admission::TrustDigestInputs;
pub(super) use admission::V2FallbackContext;
pub(super) use admission::admit_measured;
#[cfg(test)]
pub(super) use admission::admit_measured_with_fs;
pub(super) use admission::admit_root_v2_with_generation_fallback;
pub(super) use admission::admit_root_with_generation_fallback;
pub use admission::generation_keyed_trust_filename;
pub(super) use admission::generation_keyed_trust_v2_filename;
pub(super) use admission::load_compiled_pinned_trust_root_set;
pub use admission::seal_mantle_trust_from_digests;
pub use admission::seal_mantle_trust_paths;
pub use keys::canonical_signing_message;
pub use keys::generate_ed25519_seed;
pub use keys::generate_ed25519_seed_with;
pub use keys::install_captured_trusted_pubkeys_env;
pub use keys::load_operator_trusted_ed25519_public_keys;
#[cfg(test)]
pub(super) use keys::load_operator_trusted_ed25519_public_keys_from;
pub use keys::load_operator_trusted_ed25519_public_keys_from_env_value;
pub use keys::load_trusted_ed25519_public_keys_from_file;
pub use keys::parse_ed25519_seed;
pub use keys::parse_trusted_ed25519_public_keys_env;
pub use keys::parse_trusted_ed25519_public_keys_json;
pub use keys::random_staging_nonce;
pub use keys::random_staging_nonce_with;
pub use molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_V2_FILE;
pub use npkg::validate_npkg_v3_bytes;
pub use pins::validate_fleet_tcb_pins_bytes;
pub use types::DEFAULT_TRUSTED_SOURCE_GATE_PUBKEYS_FILE;
pub use types::DEV_CI_LMS_PUBKEY_BLAKE3_HEX;
pub use types::FLEET_TCB_MIN_DUAL_ISA_KERNELS;
pub use types::FLEET_TCB_PINS_FILE;
pub use types::FLEET_TCB_PINS_SCHEMA;
pub use types::FleetTcbBundlePin;
pub use types::FleetTcbPinsManifest;
pub(super) use types::LiveMantleFs;
pub use types::MANTLE_PRODUCER_PROFILE;
pub use types::MANTLE_TRUST_SCHEMA;
pub use types::MantleAdmissionNonClaims;
pub(super) use types::MantleFs;
pub use types::MantleTrust;
pub use types::NFAT_HEADER_SIZE;
pub use types::NFAT_MAX_SLICES;
pub use types::NFAT_RECORD_SIZE;
pub use types::NFAT_V1_MAGIC;
pub use types::NLD1_DIGEST_DOMAIN;
pub use types::NLD1_HEADER_PREFIX_BYTES;
pub use types::NLD1_HEADER_SIZE;
pub use types::NLD1_MAGIC;
pub use types::NLD1_MIN_LEN;
pub use types::NLD1_VERSION_V1;
pub use types::NPKG_FLAG_ELF_DYN;
pub use types::NPKG_FLAG_ELF_EXEC;
pub use types::NPKG_FLAG_FAT_MULTI_ISA;
pub use types::NPKG_FLAG_HAS_APPROVAL;
pub use types::NPKG_FLAG_HAS_EXEC_TEXT;
pub use types::NPKG_FLAG_HAS_PROOF_TABLE;
pub use types::NPKG_FLAG_HAS_WITNESS;
pub use types::NPKG_MAX_SYMBOLS;
pub use types::NPKG_PAGE_SIZE;
pub use types::NPKG_SYM_ISA_MAX;
pub use types::NPKG_SYM_NAME_MAX;
pub use types::NPKG_SYMTAB_ENTRY_SIZE;
pub use types::NPKG_V3_EXT_HDR_DOMAIN;
pub use types::NPKG_V3_HEADER_SIZE;
pub use types::NPKG_V3_MAGIC;
pub use types::NPKG_V3_VERIFICATION_DEPTH;
pub use types::NPKG_VERSION_V3;
pub use types::NPTB_ENTRY_SIZE;
pub use types::NPTB_HEADER_SIZE;
pub use types::NPTB_MAX_ENTRIES;
pub use types::NPTB_V1_MAGIC;
pub use types::NpkgV3Verification;
pub use types::SOURCE_GATE_TRUST_FILE;
pub use types::TRUSTED_SOURCE_GATE_PUBKEYS_ENV;
pub use types::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA;
pub use types::TrustedSourceGatePubkeysFile;
