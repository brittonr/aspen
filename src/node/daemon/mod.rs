//! Node daemon: local lifecycle, control dispatch, the control service, live Iroh ingress, and live
//! workflow bundles over a capability-scoped state root.
//!
//! Each submodule owns one responsibility and refers to its siblings by qualified path. The
//! `pub use` globs below are the public facade that `molten::daemon_core` re-exports.

mod access;
#[path = "preflight/mod.rs"]
mod checks;
mod encoding;
#[path = "workflow.rs"]
mod flows;
#[path = "../ingress/mod.rs"]
mod ingress;
mod lifecycle;
mod listen;
#[path = "live.rs"]
mod online;
#[path = "service/mod.rs"]
mod ops;
mod records;
#[path = "dispatch/mod.rs"]
mod route;
mod stamping;
#[path = "state/mod.rs"]
mod store;
mod trust;
mod vocabulary;
#[path = "protocol/mod.rs"]
mod wire;

#[path = "../source-binding/mod.rs"]
mod origin;
pub use origin::AttestationInput;
pub use origin::AttestationVerification;
pub use origin::AuthenticatedGate;
pub use origin::DEFAULT_TRUSTED_SOURCE_GATE_PUBKEYS_FILE;
pub use origin::DEV_CI_LMS_PUBKEY_BLAKE3_HEX;
pub use origin::FLEET_TCB_MIN_DUAL_ISA_KERNELS;
pub use origin::FLEET_TCB_PINS_FILE;
pub use origin::FLEET_TCB_PINS_SCHEMA;
pub use origin::FleetTcbBundlePin;
pub use origin::FleetTcbPinsManifest;
pub use origin::GateValidation;
pub use origin::MANTLE_PRODUCER_PROFILE;
pub use origin::MANTLE_TRUST_SCHEMA;
pub use origin::MantleAdmissionNonClaims;
pub use origin::MantleTrust;
pub use origin::NFAT_HEADER_SIZE;
pub use origin::NFAT_MAX_SLICES;
pub use origin::NFAT_RECORD_SIZE;
pub use origin::NFAT_V1_MAGIC;
pub use origin::NLD1_DIGEST_DOMAIN;
pub use origin::NLD1_HEADER_PREFIX_BYTES;
pub use origin::NLD1_HEADER_SIZE;
pub use origin::NLD1_MAGIC;
pub use origin::NLD1_MIN_LEN;
pub use origin::NLD1_VERSION_V1;
pub use origin::NPKG_FLAG_ELF_DYN;
pub use origin::NPKG_FLAG_ELF_EXEC;
pub use origin::NPKG_FLAG_FAT_MULTI_ISA;
pub use origin::NPKG_FLAG_HAS_APPROVAL;
pub use origin::NPKG_FLAG_HAS_EXEC_TEXT;
pub use origin::NPKG_FLAG_HAS_PROOF_TABLE;
pub use origin::NPKG_FLAG_HAS_WITNESS;
pub use origin::NPKG_MAX_SYMBOLS;
pub use origin::NPKG_PAGE_SIZE;
pub use origin::NPKG_SYM_ISA_MAX;
pub use origin::NPKG_SYM_NAME_MAX;
pub use origin::NPKG_SYMTAB_ENTRY_SIZE;
pub use origin::NPKG_V3_EXT_HDR_DOMAIN;
pub use origin::NPKG_V3_HEADER_SIZE;
pub use origin::NPKG_V3_MAGIC;
pub use origin::NPKG_V3_VERIFICATION_DEPTH;
pub use origin::NPKG_VERSION_V3;
pub use origin::NPTB_ENTRY_SIZE;
pub use origin::NPTB_HEADER_SIZE;
pub use origin::NPTB_MAX_ENTRIES;
pub use origin::NPTB_V1_MAGIC;
pub use origin::NpkgV3Verification;
pub use origin::SOURCE_GATE_TRUST_FILE;
pub use origin::SelectedNodeOutputValidation;
pub use origin::TRUSTED_SOURCE_GATE_PUBKEYS_ENV;
pub use origin::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA;
pub use origin::TrustDigestInputs;
pub use origin::TrustedSourceGatePubkeysFile;
pub use origin::authenticated_gate_with_root;
pub use origin::canonical_signing_message;
pub use origin::gate_validation_with_root;
pub use origin::generate_ed25519_seed;
pub use origin::generate_ed25519_seed_with;
pub use origin::generation_keyed_trust_filename;
pub use origin::install_captured_trusted_pubkeys_env;
pub use origin::load_operator_trusted_ed25519_public_keys;
pub use origin::load_operator_trusted_ed25519_public_keys_from_env_value;
pub use origin::load_trusted_ed25519_public_keys_from_file;
pub use origin::parse_ed25519_seed;
pub use origin::parse_trusted_ed25519_public_keys_env;
pub use origin::parse_trusted_ed25519_public_keys_json;
pub use origin::random_staging_nonce;
pub use origin::random_staging_nonce_with;
pub use origin::seal_mantle_trust_from_digests;
pub use origin::seal_mantle_trust_paths;
pub use origin::start_runtime_with_root;
pub use origin::validate_fleet_tcb_pins_bytes;
pub use origin::validate_npkg_v3_bytes;
pub use origin::verify_selected_node_output_with_root;
pub use origin::verify_source_attestation;

#[cfg(test)]
#[path = "protocol/parity.rs"]
mod baseline;
#[cfg(test)]
mod tests;

pub use self::access::entitlements::*;
pub use self::access::importing::*;
pub use self::access::issuance::*;
pub use self::access::peering::*;
pub use self::access::scoping::*;
pub use self::checks::delivery::*;
pub use self::checks::shaping::*;
pub use self::checks::vetting::*;
pub use self::flows::acking::*;
pub use self::flows::applying::*;
pub use self::flows::exporting::*;
pub use self::flows::reconciling::*;
pub use self::flows::verifying::*;
pub use self::lifecycle::bootstrapping::*;
pub use self::lifecycle::journal::*;
pub use self::lifecycle::running::*;
pub use self::lifecycle::stopping::*;
pub use self::lifecycle::submission::*;
pub use self::lifecycle::supervision::*;
pub use self::listen::attach::*;
pub use self::listen::chronicle::*;
pub use self::listen::endpoints::parse_live_bind_address;
pub use self::listen::endpoints::validate_live_bind_address;
pub use self::listen::listening::*;
pub use self::listen::mux::*;
pub use self::online::attestation::*;
pub use self::online::publishing::*;
pub use self::online::receiving::*;
pub use self::online::sending::*;
pub use self::ops::serving::*;
pub use self::ops::steady::*;
pub use self::records::acknowledgements::*;
pub use self::records::crashes::UncertainExternalEffectProjection;
pub use self::records::inspection::*;
pub use self::records::manifests::*;
pub use self::records::receipts::*;
pub use self::stamping::ingresses::*;
pub use self::stamping::overview::*;
pub use self::store::ambient::*;
pub use self::vocabulary::artifacts::*;
pub use self::vocabulary::bundling::*;
pub use self::vocabulary::offers::*;
pub use self::vocabulary::outcomes::*;
pub use self::vocabulary::requests::*;
pub use self::vocabulary::settings::*;
pub use self::vocabulary::transits::*;
pub use self::wire::handshake::*;
pub use self::wire::intake::*;
pub use self::wire::sequencing::*;
