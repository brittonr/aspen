//! Data structures and Clap parser introspection for `contracts/molten-cli-contract.v1.json`.
// r[impl molten.contracts.locked_cli_and_json_export]

use std::collections::BTreeMap;

use clap::ArgAction;

use super::surfaces::build_surface_contracts;

/// Top-level schema identifier for the locked `molten-cli` contract manifest.
pub const MOLTEN_CLI_CONTRACT_SCHEMA: &str = "molten.cli-contract.v1";

/// Default repository-relative path for the checked-in locked CLI contract manifest.
pub const DEFAULT_CONTRACT_PATH: &str = "contracts/molten-cli-contract.v1.json";

/// Canonical Kamacite Preserves envelope encoding name bound by all exported operational surfaces.
pub const KAMACITE_ENVELOPE_ENCODING: &str = "kamacite-preserves-packed-canonical-v2";

/// Domain separator used when computing `contract_blake3` over the canonical payload JSON bytes.
pub const CONTRACT_DIGEST_DOMAIN: &[u8] = b"aspen.molten-cli-contract.v1\0";

/// Top-level commands excluded from the production `molten` contract because they are internal test
/// harnesses or optional Cargo-feature pilots.
const EXCLUDED_MOLTEN_TOP_COMMANDS: [&str; 2] = ["spacewasm", "test"];

/// Locked `molten-cli` contract manifest serialized to `contracts/molten-cli-contract.v1.json`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoltenCliContract {
    pub schema: String,
    pub contract_version: u32,
    pub envelope_encoding: String,
    pub hash_algorithm: String,
    pub contract_blake3: String,
    pub payload: ContractPayload,
}

/// Canonical payload hashed into `contract_blake3`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractPayload {
    pub exit_codes: BTreeMap<String, ExitCodeSpec>,
    pub binaries: BTreeMap<String, BinaryContract>,
    pub surfaces: BTreeMap<String, SurfaceContract>,
}

/// Documented process exit code semantics.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExitCodeSpec {
    pub code: u8,
    pub name: String,
    pub description: String,
}

/// Introspected Clap command tree for one binary (`molten` or `aspen`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BinaryContract {
    pub binary: String,
    pub top_level_count: usize,
    pub subcommands: BTreeMap<String, CommandSpec>,
}

/// Introspected Clap command node (recursive).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandSpec {
    pub name: String,
    pub args: BTreeMap<String, ArgSpec>,
    pub subcommands: BTreeMap<String, CommandSpec>,
}

/// Introspected Clap flag or positional argument specification.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArgSpec {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub long: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    pub is_positional: bool,
    pub is_required: bool,
    pub action: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub default_values: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub possible_values: Vec<String>,
}

/// Operational surface binding CLI paths to canonical JSON/Preserves envelope schemas.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceContract {
    pub cli_roots: Vec<String>,
    pub subcommands: Vec<String>,
    pub envelope_encoding: String,
    pub envelope_schemas: BTreeMap<String, EnvelopeSchemaSpec>,
}

/// Schema contract for one JSON/Preserves operational envelope.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvelopeSchemaSpec {
    pub schema_id: String,
    pub format: String,
    pub required_fields: Vec<String>,
    pub trust_boundary: String,
}

/// Build the complete deterministic contract from the live compiled Clap parsers and schema
/// constants.
pub(crate) fn build_contract() -> molten::failures::Result<MoltenCliContract> {
    let mut binaries = BTreeMap::new();
    binaries.insert(String::from("aspen"), introspect_binary("aspen", &crate::aspen_command(), &[]));
    binaries.insert(
        String::from("molten"),
        introspect_binary("molten", &crate::molten_command(), &EXCLUDED_MOLTEN_TOP_COMMANDS),
    );

    let payload = ContractPayload {
        exit_codes: build_exit_codes(),
        binaries,
        surfaces: build_surface_contracts(),
    };
    let contract_blake3 = compute_payload_digest(&payload)?;

    Ok(MoltenCliContract {
        schema: String::from(MOLTEN_CLI_CONTRACT_SCHEMA),
        contract_version: 1,
        envelope_encoding: String::from(KAMACITE_ENVELOPE_ENCODING),
        hash_algorithm: String::from("blake3"),
        contract_blake3,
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

fn build_exit_codes() -> BTreeMap<String, ExitCodeSpec> {
    let mut map = BTreeMap::new();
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
    map
}

fn introspect_binary(binary: &str, command: &clap::Command, excluded_top: &[&str]) -> BinaryContract {
    let mut subcommands = BTreeMap::new();
    for sub in command.get_subcommands() {
        let name = sub.get_name();
        if name == "help" || sub.is_hide_set() || excluded_top.contains(&name) {
            continue;
        }
        subcommands.insert(String::from(name), introspect_command(sub));
    }
    BinaryContract {
        binary: String::from(binary),
        top_level_count: subcommands.len(),
        subcommands,
    }
}

fn introspect_command(command: &clap::Command) -> CommandSpec {
    let mut args = BTreeMap::new();
    for arg in command.get_arguments() {
        let id = arg.get_id().as_str();
        if id == "help" || id == "version" || arg.is_hide_set() {
            continue;
        }
        let key = if let Some(long) = arg.get_long() {
            format!("--{long}")
        } else if let Some(short) = arg.get_short() {
            format!("-{short}")
        } else {
            format!("<{id}>")
        };
        let mut aliases: Vec<String> = arg.get_visible_aliases().into_iter().flatten().map(String::from).collect();
        aliases.sort();
        aliases.dedup();
        let default_values: Vec<String> =
            arg.get_default_values().iter().map(|value| value.to_string_lossy().into_owned()).collect();
        let possible_values: Vec<String> = arg
            .get_possible_values()
            .into_iter()
            .filter(|value| !value.is_hide_set())
            .map(|value| String::from(value.get_name()))
            .collect();
        args.insert(key, ArgSpec {
            id: String::from(id),
            long: arg.get_long().map(String::from),
            short: arg.get_short().map(|ch| ch.to_string()),
            aliases,
            is_positional: arg.is_positional(),
            is_required: arg.is_required_set(),
            action: String::from(arg_action_name(arg.get_action())),
            default_values,
            possible_values,
        });
    }

    let mut subcommands = BTreeMap::new();
    for sub in command.get_subcommands() {
        let name = sub.get_name();
        if name == "help" || sub.is_hide_set() {
            continue;
        }
        subcommands.insert(String::from(name), introspect_command(sub));
    }

    CommandSpec {
        name: String::from(command.get_name()),
        args,
        subcommands,
    }
}

fn arg_action_name(action: &ArgAction) -> &'static str {
    match action {
        ArgAction::Set => "set",
        ArgAction::Append => "append",
        ArgAction::SetTrue => "set_true",
        ArgAction::SetFalse => "set_false",
        ArgAction::Count => "count",
        ArgAction::Help | ArgAction::HelpShort | ArgAction::HelpLong => "help",
        ArgAction::Version => "version",
        _ => "other",
    }
}
