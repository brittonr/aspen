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

mod origin_facade {
    mod gate_items {
        pub use super::super::origin::AuthenticatedGate;
        pub use super::super::origin::DEFAULT_TRUSTED_SOURCE_GATE_PUBKEYS_FILE;
        pub use super::super::origin::DEV_CI_LMS_PUBKEY_BLAKE3_HEX;
        pub use super::super::origin::FLEET_TCB_MIN_DUAL_ISA_KERNELS;
        pub use super::super::origin::FLEET_TCB_PINS_FILE;
        pub use super::super::origin::FLEET_TCB_PINS_SCHEMA;
        pub use super::super::origin::FleetTcbBundlePin;
        pub use super::super::origin::FleetTcbPinsManifest;
        pub use super::super::origin::GateValidation;
        pub use super::super::origin::MANTLE_PRODUCER_PROFILE;
        pub use super::super::origin::MANTLE_TRUST_SCHEMA;
        pub use super::super::origin::MantleAdmissionNonClaims;
    }

    mod format_items {
        pub use super::super::origin::MantleTrust;
        pub use super::super::origin::NFAT_HEADER_SIZE;
        pub use super::super::origin::NFAT_MAX_SLICES;
        pub use super::super::origin::NFAT_RECORD_SIZE;
        pub use super::super::origin::NFAT_V1_MAGIC;
        pub use super::super::origin::NLD1_DIGEST_DOMAIN;
        pub use super::super::origin::NLD1_HEADER_PREFIX_BYTES;
        pub use super::super::origin::NLD1_HEADER_SIZE;
        pub use super::super::origin::NLD1_MAGIC;
        pub use super::super::origin::NLD1_MIN_LEN;
        pub use super::super::origin::NLD1_VERSION_V1;
        pub use super::super::origin::NPKG_FLAG_ELF_DYN;
    }

    mod npkg_flags {
        pub use super::super::origin::NPKG_FLAG_ELF_EXEC;
        pub use super::super::origin::NPKG_FLAG_FAT_MULTI_ISA;
        pub use super::super::origin::NPKG_FLAG_HAS_APPROVAL;
        pub use super::super::origin::NPKG_FLAG_HAS_EXEC_TEXT;
        pub use super::super::origin::NPKG_FLAG_HAS_PROOF_TABLE;
        pub use super::super::origin::NPKG_FLAG_HAS_WITNESS;
        pub use super::super::origin::NPKG_MAX_SYMBOLS;
        pub use super::super::origin::NPKG_PAGE_SIZE;
        pub use super::super::origin::NPKG_SYM_ISA_MAX;
        pub use super::super::origin::NPKG_SYM_NAME_MAX;
        pub use super::super::origin::NPKG_SYMTAB_ENTRY_SIZE;
        pub use super::super::origin::NPKG_V3_EXT_HDR_DOMAIN;
    }

    mod npkg_consts {
        pub use super::super::origin::NPKG_V3_HEADER_SIZE;
        pub use super::super::origin::NPKG_V3_MAGIC;
        pub use super::super::origin::NPKG_V3_VERIFICATION_DEPTH;
        pub use super::super::origin::NPKG_VERSION_V3;
        pub use super::super::origin::NPTB_ENTRY_SIZE;
        pub use super::super::origin::NPTB_HEADER_SIZE;
        pub use super::super::origin::NPTB_MAX_ENTRIES;
        pub use super::super::origin::NPTB_V1_MAGIC;
        pub use super::super::origin::NpkgV3Verification;
        pub use super::super::origin::SOURCE_GATE_TRUST_FILE;
        pub use super::super::origin::SelectedNodeOutputValidation;
        pub use super::super::origin::TRUSTED_SOURCE_GATE_PUBKEYS_ENV;
    }

    mod trust_items {
        pub use super::super::origin::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA;
        pub use super::super::origin::TrustDigestInputs;
        pub use super::super::origin::TrustedSourceGatePubkeysFile;
        pub use super::super::origin::VerificationEvidence;
        pub use super::super::origin::VerificationInput;
        pub use super::super::origin::authenticated_gate_with_root;
        pub use super::super::origin::canonical_signing_message;
        pub use super::super::origin::gate_validation_with_root;
        pub use super::super::origin::generate_ed25519_seed;
        pub use super::super::origin::generate_ed25519_seed_with;
        pub use super::super::origin::generation_keyed_trust_filename;
        pub use super::super::origin::install_captured_trusted_pubkeys_env;
    }

    mod key_ops {
        pub use super::super::origin::load_operator_trusted_ed25519_public_keys;
        pub use super::super::origin::load_operator_trusted_ed25519_public_keys_from_env_value;
        pub use super::super::origin::load_trusted_ed25519_public_keys_from_file;
        pub use super::super::origin::parse_ed25519_seed;
        pub use super::super::origin::parse_trusted_ed25519_public_keys_env;
        pub use super::super::origin::parse_trusted_ed25519_public_keys_json;
        pub use super::super::origin::random_staging_nonce;
        pub use super::super::origin::random_staging_nonce_with;
        pub use super::super::origin::seal_mantle_trust_from_digests;
        pub use super::super::origin::seal_mantle_trust_paths;
        pub use super::super::origin::start_runtime_with_root;
        pub use super::super::origin::validate_fleet_tcb_pins_bytes;
    }

    mod verify_ops {
        pub use super::super::origin::SigningMessageInput;
        pub use super::super::origin::validate_npkg_v3_bytes;
        pub use super::super::origin::verify_selected_node_output_with_root;
        pub use super::super::origin::verify_source_evidence;
    }

    pub use self::format_items::*;
    pub use self::gate_items::*;
    pub use self::key_ops::*;
    pub use self::npkg_consts::*;
    pub use self::npkg_flags::*;
    pub use self::trust_items::*;
    pub use self::verify_ops::*;
}

#[cfg(test)]
#[path = "protocol/parity.rs"]
mod baseline;
#[cfg(test)]
mod tests;

mod api_facade {
    mod access_checks {
        pub use super::super::access::entitlements::*;
        pub use super::super::access::importing::*;
        pub use super::super::access::issuance::*;
        pub use super::super::access::peering::*;
        pub use super::super::access::scoping::*;
        pub use super::super::checks::delivery::*;
        pub use super::super::checks::shaping::*;
        pub use super::super::checks::vetting::*;
    }

    mod flows_lifecycle {
        pub use super::super::flows::acking::*;
        pub use super::super::flows::applying::*;
        pub use super::super::flows::exporting::*;
        pub use super::super::flows::reconciling::*;
        pub use super::super::flows::verifying::*;
        pub use super::super::lifecycle::bootstrapping::*;
        pub use super::super::lifecycle::journal::*;
        pub use super::super::lifecycle::running::*;
        pub use super::super::lifecycle::stopping::*;
        pub use super::super::lifecycle::submission::*;
        pub use super::super::lifecycle::supervision::*;
    }

    mod listen_online {
        pub use super::super::listen::attach::*;
        pub use super::super::listen::chronicle::*;
        pub use super::super::listen::endpoints::parse_live_bind_address;
        pub use super::super::listen::endpoints::validate_live_bind_address;
        pub use super::super::listen::listening::*;
        pub use super::super::listen::mux::*;
        pub use super::super::online::attestation::*;
        pub use super::super::online::publishing::*;
        pub use super::super::online::receiving::*;
        pub use super::super::online::sending::*;
    }

    mod ops_records {
        pub use super::super::ops::serving::*;
        pub use super::super::ops::steady::*;
        pub use super::super::records::acknowledgements::*;
        pub use super::super::records::crashes::UncertainExternalEffectProjection;
        pub use super::super::records::inspection::*;
        pub use super::super::records::manifests::*;
        pub use super::super::records::receipts::*;
        pub use super::super::stamping::ingresses::*;
        pub use super::super::stamping::overview::*;
        pub use super::super::store::ambient::*;
    }

    mod vocabulary_wire {
        pub use super::super::vocabulary::artifacts::*;
        pub use super::super::vocabulary::bundling::*;
        pub use super::super::vocabulary::offers::*;
        pub use super::super::vocabulary::outcomes::*;
        pub use super::super::vocabulary::requests::*;
        pub use super::super::vocabulary::settings::*;
        pub use super::super::vocabulary::transits::*;
        pub use super::super::wire::handshake::*;
        pub use super::super::wire::intake::*;
        pub use super::super::wire::sequencing::*;
    }

    pub use self::access_checks::*;
    pub use self::flows_lifecycle::*;
    pub use self::listen_online::*;
    pub use self::ops_records::*;
    pub use self::vocabulary_wire::*;
}

pub use self::api_facade::*;
pub use self::origin_facade::*;
