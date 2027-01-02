//! Deterministic export, atomic persistence, and structural drift checking for
//! `contracts/molten-cli-contract.v1.json`.
// r[impl molten.contracts.locked_cli_and_json_export]

use std::io::Write as _;

#[path = "check/compare.rs"]
mod compare;

const MAX_CONTRACT_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_REPORTED_DIFFS: usize = 32;

/// Export the deterministic canonical JSON contract and its lowercase 64-hex `contract_blake3`.
///
/// # Errors
/// Returns a [`molten::failures::Failure`] if serialization fails.
pub fn export_contract_json() -> molten::failures::Result<(String, String)> {
    let contract = super::model::build_contract()?;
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
    let expected = super::model::build_contract()?;
    let (expected_json, expected_digest) = export_contract_json()?;

    let existing_text = std::str::from_utf8(existing_bytes).map_err(|err| {
        molten::failures::Failure::invalid_harness(format!("contract drift detected: invalid UTF-8: {err}"))
    })?;
    let parsed: super::model::CommandContract = serde_json::from_str(existing_text).map_err(|err| {
        molten::failures::Failure::invalid_harness(format!("contract drift detected: invalid contract JSON: {err}"))
    })?;

    let mut diffs = compare::DiffLog::new();
    compare::diff_header(&expected, &parsed, &expected_digest, &mut diffs)?;
    compare::diff_exit_codes(&expected.payload.exit_codes, &parsed.payload.exit_codes, &mut diffs);
    compare::diff_binaries(&expected.payload.binaries, &parsed.payload.binaries, &mut diffs);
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

    debug_assert!(diffs.is_empty());
    debug_assert_eq!(existing_bytes, expected_json.as_bytes());
    Ok(expected_digest)
}

/// Read `path` with bounded size limits and verify it against the compiled CLI contract.
///
/// # Errors
/// Returns a [`molten::failures::Failure`] if `path` is missing, unreadable, oversized, or drifted.
pub fn check_contract_file(path: &std::path::Path) -> molten::failures::Result<String> {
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
    debug_assert!(metadata.is_file());
    debug_assert!(metadata.len() <= MAX_CONTRACT_FILE_BYTES);
    let bytes = std::fs::read(path).map_err(|err| {
        molten::failures::Failure::invalid_harness(format!(
            "contract drift detected: failed to read `{}`: {err}",
            path.display()
        ))
    })?;
    check_contract_bytes(&bytes)
}

pub(super) fn run_export(args: super::input::ContractExportArgs) -> molten::failures::Result<()> {
    match args.format {
        super::input::ContractFormat::Json => {}
    }

    if args.check {
        let digest = check_contract_file(&args.path)?;
        debug_assert!(!digest.is_empty());
        println!(
            "contract check ok schema={} contract_blake3={} path={}",
            super::model::MOLTEN_CLI_CONTRACT_SCHEMA,
            digest,
            args.path.display()
        );
        return Ok(());
    }

    let (rendered, digest) = export_contract_json()?;
    debug_assert!(!rendered.is_empty() && !digest.is_empty());
    if let Some(out_path) = args.out {
        write_atomic(&out_path, rendered.as_bytes())?;
        println!(
            "contract export ok schema={} contract_blake3={} out={}",
            super::model::MOLTEN_CLI_CONTRACT_SCHEMA,
            digest,
            out_path.display()
        );
    } else {
        print!("{rendered}");
    }
    Ok(())
}

fn diff_surfaces(
    expected: &std::collections::BTreeMap<String, super::model::SurfaceContract>,
    actual: &std::collections::BTreeMap<String, super::model::SurfaceContract>,
    diffs: &mut compare::DiffLog,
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
    debug_assert!(!expected.is_empty());
    debug_assert!(diffs.is_empty() || expected != actual);
}

fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> molten::failures::Result<()> {
    let parent = path.parent().filter(|dir| !dir.as_os_str().is_empty()).unwrap_or_else(|| std::path::Path::new("."));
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
