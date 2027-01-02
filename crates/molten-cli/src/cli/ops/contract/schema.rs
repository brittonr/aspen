//! Data structures, Clap parser introspection, and live struct key derivation for
//! `contracts/molten-cli-contract.v1.json`.
// r[impl molten.contracts.locked_cli_and_json_export]

#[path = "schema/reflect.rs"]
mod reflect;

/// Top-level schema identifier for the locked `molten-cli` contract manifest.
pub const MOLTEN_CLI_CONTRACT_SCHEMA: &str = "molten.cli-contract.v1";

/// Default repository-relative path for the checked-in locked CLI contract manifest.
pub const DEFAULT_CONTRACT_PATH: &str = "contracts/molten-cli-contract.v1.json";

/// Canonical Kamacite Preserves v2 binary `vein_envelope` wire encoding.
pub const KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING: &str =
    molten_preserves_core::kamacite_v2::KAMACITE_PRESERVES_FORMAT_V2;

/// Honest legacy JSON wire encoding emitted by surfaces not yet migrated onto
/// `kamacite-preserves-packed-canonical-v2`.
pub const CURRENT_JSON_ENVELOPE_ENCODING: &str = "legacy-json-v1";

/// Honest current Preserves text encoding emitted by `molten fabric-time` prior to Kamacite
/// `molten-fabric-time` migration onto `kamacite-preserves-packed-canonical-v2`.
pub const CURRENT_PRESERVES_TEXT_ENCODING: &str = "preserves-text-v1";

/// Domain separator used when computing `contract_blake3` over the canonical payload JSON bytes.
pub(crate) const CONTRACT_DIGEST_DOMAIN: &[u8] = b"aspen.molten-cli-contract.v1\0";

/// Top-level commands excluded from the production `molten` contract because they are internal test
/// harnesses or optional Cargo-feature pilots.
const EXCLUDED_MOLTEN_TOP_COMMANDS: [&str; 2] = ["spacewasm", "test"];

/// Locked `molten-cli` contract manifest serialized to `contracts/molten-cli-contract.v1.json`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CommandContract {
    pub(crate) schema: String,
    pub(crate) contract_version: u32,
    pub(crate) envelope_encoding: String,
    pub(crate) hash_algorithm: String,
    pub(crate) contract_blake3: String,
    pub(crate) non_claims: Vec<String>,
    pub(crate) payload: ContractPayload,
}

/// Canonical payload hashed into `contract_blake3`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContractPayload {
    pub(crate) exit_codes: std::collections::BTreeMap<String, ExitCodeSpec>,
    pub(crate) binaries: std::collections::BTreeMap<String, BinaryContract>,
    pub(crate) surfaces: std::collections::BTreeMap<String, SurfaceContract>,
}

/// Documented process exit code semantics.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExitCodeSpec {
    pub(crate) code: u8,
    pub(crate) name: String,
    pub(crate) description: String,
}

/// Introspected Clap command tree for one binary (`molten` or `aspen`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BinaryContract {
    pub(crate) binary: String,
    pub(crate) top_level_count: usize,
    pub(crate) subcommands: std::collections::BTreeMap<String, CommandSpec>,
}

/// Introspected Clap command node (recursive).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CommandSpec {
    pub(crate) name: String,
    pub(crate) args: std::collections::BTreeMap<String, ArgSpec>,
    pub(crate) subcommands: std::collections::BTreeMap<String, CommandSpec>,
}

fn empty_string_vec() -> Vec<String> {
    Vec::new()
}

/// Introspected Clap flag or positional argument specification.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ArgSpec {
    pub(crate) id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) long: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) short: Option<String>,
    #[serde(default = "empty_string_vec", skip_serializing_if = "Vec::is_empty")]
    pub(crate) aliases: Vec<String>,
    pub(crate) is_positional: bool,
    pub(crate) is_required: bool,
    pub(crate) action: String,
    #[serde(default = "empty_string_vec", skip_serializing_if = "Vec::is_empty")]
    pub(crate) default_values: Vec<String>,
    #[serde(default = "empty_string_vec", skip_serializing_if = "Vec::is_empty")]
    pub(crate) possible_values: Vec<String>,
}

/// Operational surface binding CLI paths to live-derived JSON/Preserves envelope schemas.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SurfaceContract {
    pub(crate) cli_roots: Vec<String>,
    pub(crate) subcommands: Vec<String>,
    pub(crate) envelope_encoding: String,
    pub(crate) non_claims: Vec<String>,
    pub(crate) envelope_schemas: std::collections::BTreeMap<String, EnvelopeSchemaSpec>,
}

/// Schema contract for one JSON/Preserves operational envelope derived from real runtime types.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EnvelopeSchemaSpec {
    pub(crate) schema_id: String,
    pub(crate) format: String,
    pub(crate) required_fields: Vec<String>,
    pub(crate) trust_boundary: String,
}

/// Derive sorted top-level JSON object keys directly from a real serialized Rust value so any
/// struct field rename, addition, or removal triggers contract drift automatically.
///
/// # Errors
/// Returns a [`molten::failures::Failure`] if `sample` fails to serialize to a JSON object.
pub fn derive_serialized_object_keys<T: serde::Serialize>(sample: &T) -> molten::failures::Result<Vec<String>> {
    let value = serde_json::to_value(sample).map_err(|err| {
        molten::failures::Failure::invalid_harness(format!("serialize envelope sample for contract export: {err}"))
    })?;
    let object = value.as_object().ok_or_else(|| {
        molten::failures::Failure::invalid_harness("envelope contract sample must serialize to a JSON object")
    })?;
    let mut keys: Vec<String> = object.keys().cloned().collect();
    keys.sort();
    Ok(keys)
}

/// Build the complete deterministic contract from the live compiled Clap parsers and real
/// serialized Rust / Preserves schema samples.
pub(crate) fn build_contract() -> molten::failures::Result<CommandContract> {
    let mut binaries = std::collections::BTreeMap::new();
    binaries.insert(String::from("aspen"), reflect::introspect_binary("aspen", &crate::aspen_command(), &[])?);
    binaries.insert(
        String::from("molten"),
        reflect::introspect_binary("molten", &crate::root_command(), &EXCLUDED_MOLTEN_TOP_COMMANDS)?,
    );

    let payload = ContractPayload {
        exit_codes: build_exit_codes(),
        binaries,
        surfaces: super::surfaces::build_surface_contracts()?,
    };
    let contract_blake3 = compute_payload_digest(&payload)?;
    debug_assert_eq!(payload.binaries.len(), 2);
    debug_assert_eq!(contract_blake3.len(), 64);

    Ok(CommandContract {
        schema: String::from(MOLTEN_CLI_CONTRACT_SCHEMA),
        contract_version: 1,
        envelope_encoding: String::from(KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING),
        hash_algorithm: String::from("blake3"),
        contract_blake3,
        non_claims: vec![
            String::from(
                "rising-tide receipts and mantle-coord leases/fences/receipts/replays emit \
                 kamacite-preserves-packed-canonical-v2 vein_envelope wire records; CLI --json stdout remains a \
                 lossless operator-inspection projection whose digests cover canonical Preserves bytes",
            ),
            String::from(
                "source-gate-trust seal-mantle-trust emits sibling kamacite-preserves-packed-canonical-v2 envelopes \
                 alongside legacy-json-v1 source-gate-trust.json; node daemon admission \
                 (src/node/source-binding/mantle/admission.rs) and production compiled PinnedTrustRoot anchor tables \
                 remain on legacy-json-v1 pending operator cutover; fabric-time currently emits preserves-text-v1 \
                 and node-runtime-ops remains legacy-json-v1",
            ),
        ],
        payload,
    })
}

/// Compute the canonical lowercase 64-hex BLAKE3 digest of `payload`.
pub(crate) fn compute_payload_digest(payload: &ContractPayload) -> molten::failures::Result<String> {
    let payload_bytes = serde_json::to_vec(payload).map_err(|err| {
        molten::failures::Failure::invalid_harness(format!("serialize contract payload for digest: {err}"))
    })?;
    let mut hasher = blake3::Hasher::new();
    hasher.update(CONTRACT_DIGEST_DOMAIN);
    hasher.update(&payload_bytes);
    Ok(hasher.finalize().to_hex().to_string())
}

fn build_exit_codes() -> std::collections::BTreeMap<String, ExitCodeSpec> {
    let mut map = std::collections::BTreeMap::new();
    map.insert(String::from("0"), ExitCodeSpec {
        code: 0,
        name: String::from("success"),
        description: String::from("Command succeeded or contract verification matched with zero drift."),
    });
    map.insert(String::from("1"), ExitCodeSpec {
        code: 1,
        name: String::from("runtime_or_contract_failure"),
        description: String::from(
            "Operation denied fail-closed, verification failed, I/O error occurred, or contract drift detected.",
        ),
    });
    map.insert(String::from("2"), ExitCodeSpec {
        code: 2,
        name: String::from("cli_usage_error"),
        description: String::from("Clap argument parsing error, unknown flag/subcommand, or missing required arg."),
    });
    debug_assert_eq!(map.len(), 3);
    debug_assert!(map.contains_key("0"));
    map
}
