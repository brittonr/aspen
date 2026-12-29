//! Deterministic export, atomic persistence, and structural drift checking for
//! `contracts/molten-cli-contract.v1.json`.
// r[impl molten.contracts.locked_cli_and_json_export]

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;

use super::args::ContractExportArgs;
use super::args::ContractFormat;
use super::schema::CommandSpec;
use super::schema::MOLTEN_CLI_CONTRACT_SCHEMA;
use super::schema::MoltenCliContract;
use super::schema::build_contract;
use super::schema::compute_payload_digest;

const MAX_CONTRACT_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_REPORTED_DIFFS: usize = 32;

/// Export the deterministic canonical JSON contract and its lowercase 64-hex `contract_blake3`.
///
/// # Errors
/// Returns a [`molten::failures::Failure`] if serialization fails.
pub fn export_contract_json() -> molten::failures::Result<(String, String)> {
    let contract = build_contract()?;
    let digest = contract.contract_blake3.clone();
    let mut rendered = serde_json::to_string_pretty(&contract).map_err(|err| {
        molten::failures::Failure::invalid_harness(format!("serialize locked CLI contract JSON: {err}"))
    })?;
    rendered.push('\n');
    Ok((rendered, digest))
}

/// Verify `existing_bytes` against the freshly compiled CLI contract and return its canonical
/// lowercase 64-hex `contract_blake3` on exact match.
///
/// # Errors
/// Returns a [`molten::failures::Failure`] reporting exact subcommand, flag, schema, or digest
/// drift whenever `existing_bytes` diverges from the compiled CLI contract.
pub fn check_contract_bytes(existing_bytes: &[u8]) -> molten::failures::Result<String> {
    let expected = build_contract()?;
    let (expected_json, expected_digest) = export_contract_json()?;

    let existing_text = std::str::from_utf8(existing_bytes).map_err(|err| {
        molten::failures::Failure::invalid_harness(format!("contract drift detected: invalid UTF-8: {err}"))
    })?;
    let parsed: MoltenCliContract = serde_json::from_str(existing_text).map_err(|err| {
        molten::failures::Failure::invalid_harness(format!("contract drift detected: invalid contract JSON: {err}"))
    })?;

    let mut diffs = Vec::new();
    if parsed.schema != expected.schema {
        diffs.push(format!("schema: expected `{}` got `{}`", expected.schema, parsed.schema));
    }
    if parsed.contract_version != expected.contract_version {
        diffs.push(format!("contract_version: expected {} got {}", expected.contract_version, parsed.contract_version));
    }
    if parsed.envelope_encoding != expected.envelope_encoding {
        diffs.push(format!(
            "envelope_encoding: expected `{}` got `{}`",
            expected.envelope_encoding, parsed.envelope_encoding
        ));
    }
    if parsed.hash_algorithm != expected.hash_algorithm {
        diffs.push(format!("hash_algorithm: expected `{}` got `{}`", expected.hash_algorithm, parsed.hash_algorithm));
    }
    if parsed.non_claims != expected.non_claims {
        diffs.push(String::from("non_claims: drifted from compiled contract"));
    }
    if molten::codec::content_ref_from_hex(&parsed.contract_blake3).is_err() {
        diffs.push(format!(
            "contract_blake3: non-canonical digest `{}` (expected 64 lowercase hex chars)",
            parsed.contract_blake3
        ));
    }
    let parsed_recomputed = compute_payload_digest(&parsed.payload)?;
    if parsed.contract_blake3 != parsed_recomputed {
        diffs.push(format!(
            "contract_blake3: self-digest mismatch (recorded `{}` != payload digest `{}`)",
            parsed.contract_blake3, parsed_recomputed
        ));
    }
    if parsed.contract_blake3 != expected_digest {
        diffs.push(format!("contract_blake3: expected `{}` got `{}`", expected_digest, parsed.contract_blake3));
    }

    diff_exit_codes(&expected.payload.exit_codes, &parsed.payload.exit_codes, &mut diffs);
    diff_binaries(&expected.payload.binaries, &parsed.payload.binaries, &mut diffs);
    diff_surfaces(&expected.payload.surfaces, &parsed.payload.surfaces, &mut diffs);

    if existing_bytes != expected_json.as_bytes() && diffs.is_empty() {
        diffs.push(String::from(
            "byte-level canonical formatting drift (re-export with `molten contract export --format json --out <path>`)",
        ));
    }

    if !diffs.is_empty() {
        let shown: Vec<&str> = diffs.iter().take(MAX_REPORTED_DIFFS).map(String::as_str).collect();
        let overflow = diffs.len().saturating_sub(MAX_REPORTED_DIFFS);
        let suffix = if overflow > 0 {
            format!("\n  ... and {overflow} more differences")
        } else {
            String::new()
        };
        return Err(molten::failures::Failure::invalid_harness(format!(
            "contract drift detected ({} differences):\n  - {}{suffix}",
            diffs.len(),
            shown.join("\n  - ")
        )));
    }

    Ok(expected_digest)
}

/// Read `path` with bounded size limits and verify it against the compiled CLI contract.
///
/// # Errors
/// Returns a [`molten::failures::Failure`] if `path` is missing, unreadable, oversized, or drifted.
pub fn check_contract_file(path: &Path) -> molten::failures::Result<String> {
    let metadata = std::fs::metadata(path).map_err(|err| {
        molten::failures::Failure::invalid_harness(format!(
            "contract drift detected: failed to read `{}`: {err}",
            path.display()
        ))
    })?;
    if !metadata.is_file() {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "contract drift detected: `{}` is not a regular file",
            path.display()
        )));
    }
    if metadata.len() > MAX_CONTRACT_FILE_BYTES {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "contract drift detected: `{}` exceeds {} byte limit",
            path.display(),
            MAX_CONTRACT_FILE_BYTES
        )));
    }
    let bytes = std::fs::read(path).map_err(|err| {
        molten::failures::Failure::invalid_harness(format!(
            "contract drift detected: failed to read `{}`: {err}",
            path.display()
        ))
    })?;
    check_contract_bytes(&bytes)
}

pub(super) fn run_export(args: ContractExportArgs) -> molten::failures::Result<()> {
    match args.format {
        ContractFormat::Json => {}
    }

    if args.check {
        let digest = check_contract_file(&args.path)?;
        println!(
            "contract check ok schema={} contract_blake3={} path={}",
            MOLTEN_CLI_CONTRACT_SCHEMA,
            digest,
            args.path.display()
        );
        return Ok(());
    }

    let (rendered, digest) = export_contract_json()?;
    if let Some(out_path) = args.out {
        write_atomic(&out_path, rendered.as_bytes())?;
        println!(
            "contract export ok schema={} contract_blake3={} out={}",
            MOLTEN_CLI_CONTRACT_SCHEMA,
            digest,
            out_path.display()
        );
    } else {
        print!("{rendered}");
    }
    Ok(())
}

fn diff_exit_codes(
    expected: &BTreeMap<String, super::schema::ExitCodeSpec>,
    actual: &BTreeMap<String, super::schema::ExitCodeSpec>,
    diffs: &mut Vec<String>,
) {
    for (key, spec) in expected {
        match actual.get(key) {
            None => diffs.push(format!("exit_codes.{key}: missing in locked contract")),
            Some(found) if found != spec => {
                diffs.push(format!("exit_codes.{key}: changed (expected `{}` got `{}`)", spec.name, found.name));
            }
            Some(_) => {}
        }
    }
    for key in actual.keys() {
        if !expected.contains_key(key) {
            diffs.push(format!("exit_codes.{key}: unexpected extra exit code in locked contract"));
        }
    }
}

fn diff_binaries(
    expected: &BTreeMap<String, super::schema::BinaryContract>,
    actual: &BTreeMap<String, super::schema::BinaryContract>,
    diffs: &mut Vec<String>,
) {
    for (bin_name, exp_bin) in expected {
        let Some(act_bin) = actual.get(bin_name) else {
            diffs.push(format!("binaries.{bin_name}: missing in locked contract"));
            continue;
        };
        if exp_bin.top_level_count != act_bin.top_level_count {
            diffs.push(format!(
                "binaries.{bin_name}.top_level_count: expected {} got {}",
                exp_bin.top_level_count, act_bin.top_level_count
            ));
        }
        diff_subcommand_map(bin_name, &exp_bin.subcommands, &act_bin.subcommands, diffs);
    }
    for bin_name in actual.keys() {
        if !expected.contains_key(bin_name) {
            diffs.push(format!("binaries.{bin_name}: unexpected extra binary in locked contract"));
        }
    }
}

fn diff_subcommand_map(
    prefix: &str,
    expected: &BTreeMap<String, CommandSpec>,
    actual: &BTreeMap<String, CommandSpec>,
    diffs: &mut Vec<String>,
) {
    for (name, exp_cmd) in expected {
        let path = format!("{prefix} {name}");
        let Some(act_cmd) = actual.get(name) else {
            diffs.push(format!("subcommand `{path}`: missing in locked contract"));
            continue;
        };
        diff_args(&path, &exp_cmd.args, &act_cmd.args, diffs);
        diff_subcommand_map(&path, &exp_cmd.subcommands, &act_cmd.subcommands, diffs);
    }
    for name in actual.keys() {
        if !expected.contains_key(name) {
            diffs.push(format!("subcommand `{prefix} {name}`: removed from compiled CLI"));
        }
    }
}

fn diff_args(
    cmd_path: &str,
    expected: &BTreeMap<String, super::schema::ArgSpec>,
    actual: &BTreeMap<String, super::schema::ArgSpec>,
    diffs: &mut Vec<String>,
) {
    for (key, exp_arg) in expected {
        match actual.get(key) {
            None => diffs.push(format!("flag `{cmd_path} {key}`: missing in locked contract")),
            Some(act_arg) if act_arg != exp_arg => {
                diffs.push(format!(
                    "flag `{cmd_path} {key}`: specification drifted (required {}->{}, action {}->{})",
                    act_arg.is_required, exp_arg.is_required, act_arg.action, exp_arg.action
                ));
            }
            Some(_) => {}
        }
    }
    for key in actual.keys() {
        if !expected.contains_key(key) {
            diffs.push(format!("flag `{cmd_path} {key}`: removed or renamed in compiled CLI"));
        }
    }
}

fn diff_surfaces(
    expected: &BTreeMap<String, super::schema::SurfaceContract>,
    actual: &BTreeMap<String, super::schema::SurfaceContract>,
    diffs: &mut Vec<String>,
) {
    for (surface, exp_surface) in expected {
        let Some(act_surface) = actual.get(surface) else {
            diffs.push(format!("surfaces.{surface}: missing in locked contract"));
            continue;
        };
        if exp_surface.cli_roots != act_surface.cli_roots {
            diffs.push(format!("surfaces.{surface}.cli_roots: drifted"));
        }
        if exp_surface.subcommands != act_surface.subcommands {
            diffs.push(format!("surfaces.{surface}.subcommands: drifted"));
        }
        if exp_surface.envelope_encoding != act_surface.envelope_encoding {
            diffs.push(format!(
                "surfaces.{surface}.envelope_encoding: expected `{}` got `{}`",
                exp_surface.envelope_encoding, act_surface.envelope_encoding
            ));
        }
        if exp_surface.non_claims != act_surface.non_claims {
            diffs.push(format!("surfaces.{surface}.non_claims: drifted"));
        }
        for (schema_key, exp_schema) in &exp_surface.envelope_schemas {
            match act_surface.envelope_schemas.get(schema_key) {
                None => diffs.push(format!("surfaces.{surface}.envelope_schemas.{schema_key}: missing")),
                Some(act_schema) if act_schema != exp_schema => {
                    diffs.push(format!(
                        "surfaces.{surface}.envelope_schemas.{schema_key}: drifted (expected `{}` got `{}`)",
                        exp_schema.schema_id, act_schema.schema_id
                    ));
                }
                Some(_) => {}
            }
        }
        for schema_key in act_surface.envelope_schemas.keys() {
            if !exp_surface.envelope_schemas.contains_key(schema_key) {
                diffs.push(format!("surfaces.{surface}.envelope_schemas.{schema_key}: unexpected extra schema"));
            }
        }
    }
    for surface in actual.keys() {
        if !expected.contains_key(surface) {
            diffs.push(format!("surfaces.{surface}: unexpected extra surface in locked contract"));
        }
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> molten::failures::Result<()> {
    let parent = path.parent().filter(|dir| !dir.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent).map_err(molten::failures::Failure::from)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(molten::failures::Failure::from)?;
    temp.write_all(bytes).map_err(molten::failures::Failure::from)?;
    temp.as_file().sync_all().map_err(molten::failures::Failure::from)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        temp.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o644))
            .map_err(molten::failures::Failure::from)?;
    }
    temp.persist(path).map_err(|err| molten::failures::Failure::from(err.error))?;
    Ok(())
}
