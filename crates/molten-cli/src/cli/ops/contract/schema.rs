//! Data structures, Clap parser introspection, and live struct key derivation for
//! `contracts/molten-cli-contract.v1.json`.
// r[impl molten.contracts.locked_cli_and_json_export]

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
    pub non_claims: Vec<String>,
    pub payload: ContractPayload,
}

/// Canonical payload hashed into `contract_blake3`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractPayload {
    pub exit_codes: std::collections::BTreeMap<String, ExitCodeSpec>,
    pub binaries: std::collections::BTreeMap<String, BinaryContract>,
    pub surfaces: std::collections::BTreeMap<String, SurfaceContract>,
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
    pub subcommands: std::collections::BTreeMap<String, CommandSpec>,
}

/// Introspected Clap command node (recursive).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandSpec {
    pub name: String,
    pub args: std::collections::BTreeMap<String, ArgSpec>,
    pub subcommands: std::collections::BTreeMap<String, CommandSpec>,
}

fn empty_string_vec() -> Vec<String> {
    Vec::new()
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
    #[serde(default = "empty_string_vec", skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    pub is_positional: bool,
    pub is_required: bool,
    pub action: String,
    #[serde(default = "empty_string_vec", skip_serializing_if = "Vec::is_empty")]
    pub default_values: Vec<String>,
    #[serde(default = "empty_string_vec", skip_serializing_if = "Vec::is_empty")]
    pub possible_values: Vec<String>,
}

/// Operational surface binding CLI paths to live-derived JSON/Preserves envelope schemas.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceContract {
    pub cli_roots: Vec<String>,
    pub subcommands: Vec<String>,
    pub envelope_encoding: String,
    pub non_claims: Vec<String>,
    pub envelope_schemas: std::collections::BTreeMap<String, EnvelopeSchemaSpec>,
}

/// Schema contract for one JSON/Preserves operational envelope derived from real runtime types.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvelopeSchemaSpec {
    pub schema_id: String,
    pub format: String,
    pub required_fields: Vec<String>,
    pub trust_boundary: String,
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
pub(crate) fn build_contract() -> molten::failures::Result<MoltenCliContract> {
    let mut binaries = std::collections::BTreeMap::new();
    binaries.insert(String::from("aspen"), introspect_binary("aspen", &crate::aspen_command(), &[])?);
    binaries.insert(
        String::from("molten"),
        introspect_binary("molten", &crate::molten_command(), &EXCLUDED_MOLTEN_TOP_COMMANDS)?,
    );

    let payload = ContractPayload {
        exit_codes: build_exit_codes(),
        binaries,
        surfaces: super::surfaces::build_surface_contracts()?,
    };
    let contract_blake3 = compute_payload_digest(&payload)?;

    Ok(MoltenCliContract {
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
    map
}

const MAX_CONTRACT_SUBCOMMANDS: usize = 256;
const MAX_CONTRACT_ARGS: usize = 256;

fn introspect_binary(
    binary: &str,
    command: &clap::Command,
    excluded_top: &[&str],
) -> molten::failures::Result<BinaryContract> {
    let mut subcommands = std::collections::BTreeMap::new();
    for sub in command.get_subcommands() {
        let name = sub.get_name();
        if name == "help" || sub.is_hide_set() || excluded_top.contains(&name) {
            continue;
        }
        if subcommands.len() >= MAX_CONTRACT_SUBCOMMANDS {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "binary `{binary}` exceeds {MAX_CONTRACT_SUBCOMMANDS} top-level subcommands bound"
            )));
        }
        subcommands.insert(String::from(name), introspect_command(sub)?);
    }
    Ok(BinaryContract {
        binary: String::from(binary),
        top_level_count: subcommands.len(),
        subcommands,
    })
}

const MAX_CONTRACT_COMMAND_DEPTH: usize = 32;
const MAX_CONTRACT_TOTAL_COMMANDS: usize = 4_096;

enum IntrospectFrame<'a> {
    Enter {
        command: &'a clap::Command,
        depth: usize,
    },
    Finish {
        name: String,
        args: std::collections::BTreeMap<String, ArgSpec>,
        child_count: usize,
    },
}

fn introspect_command_args(
    command: &clap::Command,
) -> molten::failures::Result<std::collections::BTreeMap<String, ArgSpec>> {
    let mut args = std::collections::BTreeMap::new();
    for arg in command.get_arguments() {
        let id = arg.get_id().as_str();
        if id == "help" || id == "version" || arg.is_hide_set() {
            continue;
        }
        if args.len() >= MAX_CONTRACT_ARGS {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "command `{}` exceeds {MAX_CONTRACT_ARGS} arguments bound",
                command.get_name()
            )));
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
        let action = String::from(arg_action_name(arg.get_action())?);
        args.insert(key, ArgSpec {
            id: String::from(id),
            long: arg.get_long().map(String::from),
            short: arg.get_short().map(|ch| ch.to_string()),
            aliases,
            is_positional: arg.is_positional(),
            is_required: arg.is_required_set(),
            action,
            default_values,
            possible_values,
        });
    }
    Ok(args)
}

struct CommandIntrospector<'a> {
    stack: Vec<IntrospectFrame<'a>>,
    completed: Vec<CommandSpec>,
    visited_commands: usize,
}

impl<'a> CommandIntrospector<'a> {
    fn enter(&mut self, command: &'a clap::Command, depth: usize) -> molten::failures::Result<()> {
        if depth > MAX_CONTRACT_COMMAND_DEPTH {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "command `{}` exceeds {MAX_CONTRACT_COMMAND_DEPTH} nesting depth bound",
                command.get_name()
            )));
        }
        self.visited_commands = self.visited_commands.saturating_add(1);
        if self.visited_commands > MAX_CONTRACT_TOTAL_COMMANDS {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "command tree exceeds {MAX_CONTRACT_TOTAL_COMMANDS} total commands bound"
            )));
        }
        let args = introspect_command_args(command)?;
        let mut visible_subs: Vec<&clap::Command> = Vec::new();
        for sub in command.get_subcommands() {
            let name = sub.get_name();
            if name == "help" || sub.is_hide_set() {
                continue;
            }
            if visible_subs.len() >= MAX_CONTRACT_SUBCOMMANDS {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "command `{}` exceeds {MAX_CONTRACT_SUBCOMMANDS} subcommands bound",
                    command.get_name()
                )));
            }
            visible_subs.push(sub);
        }
        let needed = visible_subs.len().saturating_add(1);
        if self.stack.len().saturating_add(needed) > MAX_CONTRACT_TOTAL_COMMANDS {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "command tree exceeds {MAX_CONTRACT_TOTAL_COMMANDS} total commands bound"
            )));
        }
        self.stack.push(IntrospectFrame::Finish {
            name: String::from(command.get_name()),
            args,
            child_count: visible_subs.len(),
        });
        for sub in visible_subs.into_iter().rev() {
            self.stack.push(IntrospectFrame::Enter {
                command: sub,
                depth: depth.saturating_add(1),
            });
        }
        Ok(())
    }

    fn finish(
        &mut self,
        name: String,
        args: std::collections::BTreeMap<String, ArgSpec>,
        child_count: usize,
    ) -> molten::failures::Result<()> {
        let mut subcommands = std::collections::BTreeMap::new();
        for _ in 0..child_count {
            if subcommands.len() >= MAX_CONTRACT_SUBCOMMANDS {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "command `{name}` exceeds {MAX_CONTRACT_SUBCOMMANDS} subcommands bound"
                )));
            }
            let child = self.completed.pop().ok_or_else(|| {
                molten::failures::Failure::invalid_harness("internal contract introspection stack underflow")
            })?;
            subcommands.insert(child.name.clone(), child);
        }
        if self.completed.len() >= MAX_CONTRACT_TOTAL_COMMANDS {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "command tree exceeds {MAX_CONTRACT_TOTAL_COMMANDS} total commands bound"
            )));
        }
        self.completed.push(CommandSpec {
            name,
            args,
            subcommands,
        });
        Ok(())
    }
}

fn introspect_command(command: &clap::Command) -> molten::failures::Result<CommandSpec> {
    let mut walker = CommandIntrospector {
        stack: Vec::with_capacity(16),
        completed: Vec::with_capacity(16),
        visited_commands: 0,
    };
    walker.stack.push(IntrospectFrame::Enter { command, depth: 0 });

    while let Some(frame) = walker.stack.pop() {
        match frame {
            IntrospectFrame::Enter { command, depth } => walker.enter(command, depth)?,
            IntrospectFrame::Finish {
                name,
                args,
                child_count,
            } => walker.finish(name, args, child_count)?,
        }
    }

    walker.completed.pop().ok_or_else(|| {
        molten::failures::Failure::invalid_harness("internal contract introspection produced no command spec")
    })
}

fn arg_action_name(action: &clap::ArgAction) -> molten::failures::Result<&'static str> {
    match action {
        clap::ArgAction::Set => Ok("set"),
        clap::ArgAction::Append => Ok("append"),
        clap::ArgAction::SetTrue => Ok("set_true"),
        clap::ArgAction::SetFalse => Ok("set_false"),
        clap::ArgAction::Count => Ok("count"),
        clap::ArgAction::Help | clap::ArgAction::HelpShort | clap::ArgAction::HelpLong => Ok("help"),
        clap::ArgAction::Version => Ok("version"),
        unsupported => Err(molten::failures::Failure::invalid_harness(format!(
            "unsupported clap ArgAction variant in locked CLI contract: {unsupported:?}"
        ))),
    }
}
