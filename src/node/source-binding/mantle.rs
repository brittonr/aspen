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

#[path = "mantle/admission.rs"]
pub(super) mod admission;
#[path = "mantle/pins.rs"]
mod anchors;
#[path = "mantle/npkg.rs"]
mod pkg;
#[path = "mantle/keys.rs"]
pub(super) mod signers;
#[path = "mantle/types.rs"]
pub(super) mod types;
#[path = "mantle/validate.rs"]
mod verify;

pub(super) use types::MantleFs;

mod facade {
    mod admission_ops {
        pub use molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_V2_FILE;

        pub use super::super::admission::SigningMessageInput;
        pub use super::super::admission::TrustDigestInputs;
        pub use super::super::admission::generation_keyed_trust_filename;
        pub use super::super::admission::seal_mantle_trust_from_digests;
        pub use super::super::admission::seal_mantle_trust_paths;
        pub use super::super::anchors::validate_fleet_tcb_pins_bytes;
        pub use super::super::pkg::validate_npkg_v3_bytes;
    }

    mod signer_ops {
        pub use super::super::signers::canonical_signing_message;
        pub use super::super::signers::generate_ed25519_seed;
        pub use super::super::signers::generate_ed25519_seed_with;
        pub use super::super::signers::install_captured_trusted_pubkeys_env;
        pub use super::super::signers::load_operator_trusted_ed25519_public_keys;
        pub use super::super::signers::load_operator_trusted_ed25519_public_keys_from_env_value;
        pub use super::super::signers::load_trusted_ed25519_public_keys_from_file;
        pub use super::super::signers::parse_ed25519_seed;
        pub use super::super::signers::parse_trusted_ed25519_public_keys_env;
        pub use super::super::signers::parse_trusted_ed25519_public_keys_json;
        pub use super::super::signers::random_staging_nonce;
        pub use super::super::signers::random_staging_nonce_with;
    }

    mod trust_types {
        pub use super::super::types::DEFAULT_TRUSTED_SOURCE_GATE_PUBKEYS_FILE;
        pub use super::super::types::DEV_CI_LMS_PUBKEY_BLAKE3_HEX;
        pub use super::super::types::FLEET_TCB_MIN_DUAL_ISA_KERNELS;
        pub use super::super::types::FLEET_TCB_PINS_FILE;
        pub use super::super::types::FLEET_TCB_PINS_SCHEMA;
        pub use super::super::types::FleetTcbBundlePin;
        pub use super::super::types::FleetTcbPinsManifest;
        pub use super::super::types::MANTLE_PRODUCER_PROFILE;
        pub use super::super::types::MANTLE_TRUST_SCHEMA;
        pub use super::super::types::MantleAdmissionNonClaims;
        pub use super::super::types::MantleTrust;
        pub use super::super::types::NpkgV3Verification;
    }

    mod npkg_format {
        pub use super::super::types::NFAT_HEADER_SIZE;
        pub use super::super::types::NFAT_MAX_SLICES;
        pub use super::super::types::NFAT_RECORD_SIZE;
        pub use super::super::types::NFAT_V1_MAGIC;
        pub use super::super::types::NLD1_DIGEST_DOMAIN;
        pub use super::super::types::NLD1_HEADER_PREFIX_BYTES;
        pub use super::super::types::NLD1_HEADER_SIZE;
        pub use super::super::types::NLD1_MAGIC;
        pub use super::super::types::NLD1_MIN_LEN;
        pub use super::super::types::NLD1_VERSION_V1;
        pub use super::super::types::NPKG_FLAG_ELF_DYN;
        pub use super::super::types::NPKG_FLAG_ELF_EXEC;
    }

    mod npkg_flags {
        pub use super::super::types::NPKG_FLAG_FAT_MULTI_ISA;
        pub use super::super::types::NPKG_FLAG_HAS_APPROVAL;
        pub use super::super::types::NPKG_FLAG_HAS_EXEC_TEXT;
        pub use super::super::types::NPKG_FLAG_HAS_PROOF_TABLE;
        pub use super::super::types::NPKG_FLAG_HAS_WITNESS;
        pub use super::super::types::NPKG_MAX_SYMBOLS;
        pub use super::super::types::NPKG_PAGE_SIZE;
        pub use super::super::types::NPKG_SYM_ISA_MAX;
        pub use super::super::types::NPKG_SYM_NAME_MAX;
        pub use super::super::types::NPKG_SYMTAB_ENTRY_SIZE;
        pub use super::super::types::NPKG_V3_EXT_HDR_DOMAIN;
        pub use super::super::types::NPKG_V3_HEADER_SIZE;
    }

    mod npkg_proofs {
        pub use super::super::types::NPKG_V3_MAGIC;
        pub use super::super::types::NPKG_V3_VERIFICATION_DEPTH;
        pub use super::super::types::NPKG_VERSION_V3;
        pub use super::super::types::NPTB_ENTRY_SIZE;
        pub use super::super::types::NPTB_HEADER_SIZE;
        pub use super::super::types::NPTB_MAX_ENTRIES;
        pub use super::super::types::NPTB_V1_MAGIC;
        pub use super::super::types::SOURCE_GATE_TRUST_FILE;
        pub use super::super::types::TRUSTED_SOURCE_GATE_PUBKEYS_ENV;
        pub use super::super::types::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA;
        pub use super::super::types::TrustedSourceGatePubkeysFile;
    }

    pub use self::admission_ops::*;
    pub use self::npkg_flags::*;
    pub use self::npkg_format::*;
    pub use self::npkg_proofs::*;
    pub use self::signer_ops::*;
    pub use self::trust_types::*;
}

pub use self::facade::*;
