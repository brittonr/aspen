//! Shared constants, public schema structs, and filesystem abstraction for Mantle admission.

// pqc-interop-quarantine: molten-node-source-trust-v2-mantle Ed25519 signature schema interop

mod policy_consts {
    pub const MANTLE_TRUST_SCHEMA: &str = "molten-node-source-trust-v2-mantle";
    pub const MANTLE_PRODUCER_PROFILE: &str = "mantle-zero-nix-fleet-tcb-v2";
    pub const FLEET_TCB_PINS_SCHEMA: &str = "noble-fleet-tcb-npkg-v3-manifest/v1";
    pub const FLEET_TCB_PINS_FILE: &str = "fleet-tcb-pins.json";
    pub const FLEET_TCB_MIN_DUAL_ISA_KERNELS: u64 = 32;
    pub const TRUSTED_SOURCE_GATE_PUBKEYS_ENV: &str = "MOLTEN_TRUSTED_SOURCE_GATE_PUBKEYS";
    pub const DEFAULT_TRUSTED_SOURCE_GATE_PUBKEYS_FILE: &str = "/etc/molten/trusted-source-gate-pubkeys.json";
    pub const TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA: &str = "molten-trusted-source-gate-pubkeys-v1";
    pub const DEV_CI_LMS_PUBKEY_BLAKE3_HEX: &str = "68b037bd70adb2f75b65676800f5b6b3623852fc8398415276368cce70f54ad8";
    pub const SOURCE_GATE_TRUST_FILE: &str = "source-gate-trust.json";
}

mod npkg_flags {
    pub const NPKG_V3_HEADER_SIZE: usize = 576;
    pub const NPKG_V3_MAGIC: &[u8; 8] = b"NPKG\x03\x00\x00\x00";
    pub const NPKG_VERSION_V3: u32 = 3;
    pub const NPKG_FLAG_HAS_EXEC_TEXT: u32 = 1 << 0;
    pub const NPKG_FLAG_HAS_WITNESS: u32 = 1 << 1;
    pub const NPKG_FLAG_HAS_APPROVAL: u32 = 1 << 2;
    pub const NPKG_FLAG_ELF_EXEC: u32 = 1 << 3;
    pub const NPKG_FLAG_ELF_DYN: u32 = 1 << 4;
    pub const NPKG_FLAG_FAT_MULTI_ISA: u32 = 1 << 5;
    pub const NPKG_FLAG_HAS_PROOF_TABLE: u32 = 1 << 6;
    pub const NPKG_V3_VERIFICATION_DEPTH: u32 = 3;
    pub const NPKG_V3_EXT_HDR_DOMAIN: &[u8] = b"noble-npkg-v3-ext-hdr/v1\0";
}

mod npkg_layout {
    pub const NPKG_PAGE_SIZE: u64 = 4096;
    pub const NPKG_SYMTAB_ENTRY_SIZE: u32 = 128;
    pub const NPKG_SYM_NAME_MAX: usize = 64;
    pub const NPKG_SYM_ISA_MAX: usize = 48;
    pub const NPKG_MAX_SYMBOLS: u32 = 4096;
    pub const NFAT_V1_MAGIC: &[u8; 8] = b"NFAT\x01\x00\x00\x00";
    pub const NFAT_HEADER_SIZE: usize = 16;
    pub const NFAT_RECORD_SIZE: usize = 64;
    pub const NFAT_MAX_SLICES: u32 = 16;
}

mod nld_consts {
    pub const NPTB_V1_MAGIC: &[u8; 8] = b"NPTB\x01\x00\x00\x00";
    pub const NPTB_HEADER_SIZE: usize = 16;
    pub const NPTB_ENTRY_SIZE: usize = 256;
    pub const NPTB_MAX_ENTRIES: u32 = 4096;
    pub const NLD1_MAGIC: &[u8; 4] = b"NLD1";
    pub const NLD1_VERSION_V1: u16 = 1;
    pub const NLD1_HEADER_PREFIX_BYTES: usize = 64;
    pub const NLD1_HEADER_SIZE: usize = 96;
    pub const NLD1_MIN_LEN: u64 = 96;
    pub const NLD1_DIGEST_DOMAIN: &[u8] = b"noble-lean-delta-export/v1\0";
}

pub use self::nld_consts::*;
pub use self::npkg_flags::*;
pub use self::npkg_layout::*;
pub use self::policy_consts::*;

pub(super) const SOURCE_GATE_TRUST_MAX_BYTES: u64 = 16_384;
pub(super) const FLEET_TCB_PINS_MAX_BYTES: u64 = 1_048_576;
pub(super) const FLEET_TCB_NPKG_MAX_BYTES: u64 = 128 * 1024 * 1024;
pub(super) const FLEET_TCB_TOTAL_NPKG_MAX_BYTES: u64 = 512 * 1024 * 1024;
pub(super) const MAX_FLEET_TCB_BUNDLES: usize = 256;
pub(super) const TRUSTED_PUBKEYS_MAX_BYTES: u64 = 65_536;
pub(super) const MAX_TRUSTED_PUBKEYS: usize = 64;
pub(super) const MAX_HOST_BYTES: usize = 255;
pub(super) const MAX_BUNDLE_FILENAME_BYTES: usize = 255;

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct MantleTrust {
    pub schema: String,
    pub host: String,
    pub molten_bin_path: String,
    pub molten_bin_blake3: String,
    pub fleet_tcb_ca_dir: String,
    pub fleet_tcb_pins_blake3: String,
    pub ed25519_public_key: String,
    pub signature_hex: String,
}

const fn absent_string() -> Option<String> {
    None
}

const fn absent_u64() -> Option<u64> {
    None
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct FleetTcbBundlePin {
    #[serde(alias = "file", alias = "path", alias = "bundle")]
    pub filename: String,
    #[serde(alias = "npkg_blake3", alias = "artifact_blake3")]
    pub blake3: String,
    #[serde(default = "absent_string", skip_serializing_if = "Option::is_none")]
    pub lms_pubkey_blake3: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct FleetTcbPinsManifest {
    pub schema: String,
    #[serde(default = "absent_u64", skip_serializing_if = "Option::is_none")]
    pub total_dual_isa_kernels: Option<u64>,
    pub bundles: Vec<FleetTcbBundlePin>,
    #[serde(default = "absent_string", skip_serializing_if = "Option::is_none")]
    pub lms_pubkey_blake3: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct TrustedSourceGatePubkeysFile {
    pub schema: String,
    pub ed25519_public_keys: Vec<String>,
}

/// Structural verification result for a single `.npkg v3` bundle.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NpkgV3Verification {
    pub blake3: blake3::Hash,
    pub size_bytes: u64,
    pub nld1_entry_count: usize,
}

/// Explicit honest non-claims recorded in every Mantle source-gate admission receipt.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct MantleAdmissionNonClaims {
    pub nld1_cic_replayed: bool,
    pub lms_signature_verified: bool,
}

impl MantleAdmissionNonClaims {
    pub const STRUCTURAL_AND_BLAKE3_ONLY: Self = Self {
        nld1_cic_replayed: false,
        lms_signature_verified: false,
    };
}

pub(super) struct NpkgV3ExtHeader {
    pub(super) proof_table_offset_bytes: u64,
    pub(super) proof_table_len: u64,
    pub(super) proof_entry_count: u32,
    pub(super) proof_table_blake3: [u8; 32],
}

pub(super) struct VerifiedFleetTcbBundle {
    pub(super) filename: String,
    pub(super) blake3_ref: String,
    pub(super) size_bytes: u64,
    pub(super) nld1_entry_count: usize,
}

pub(super) struct VerifiedFleetTcbCaDir {
    pub(super) pins_hash: blake3::Hash,
    pub(super) verified_bundles: Vec<VerifiedFleetTcbBundle>,
    pub(super) non_claims: MantleAdmissionNonClaims,
}

pub(super) struct ParsedMantleTrust {
    pub(super) trust: MantleTrust,
    pub(super) expected_bin_hash: blake3::Hash,
    pub(super) expected_pins_hash: blake3::Hash,
    pub(super) signature: ed25519_dalek::Signature,
}

pub(in super::super) trait MantleFs {
    fn open_ca_dir(&self, path: &std::path::Path) -> crate::failures::Result<cap_std::fs::Dir>;
    fn measure_selected_binary(&self, path: &std::path::Path) -> crate::failures::Result<blake3::Hash>;
}

pub(in super::super) struct LiveMantleFs;

impl MantleFs for LiveMantleFs {
    fn open_ca_dir(&self, path: &std::path::Path) -> crate::failures::Result<cap_std::fs::Dir> {
        super::verify::open_regular_directory(path, "fleet_tcb_ca_dir")
    }

    fn measure_selected_binary(&self, path: &std::path::Path) -> crate::failures::Result<blake3::Hash> {
        super::verify::measure_regular_binary_path(path)
    }
}
