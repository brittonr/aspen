//! Fleet capability matrix projection (`matrix`) and fail-closed world promotion checks
//! (`promote-check`).
// pqc-interop-quarantine: Rising-Tide v1 Ed25519 receipt verification interop pending ML-DSA-87
// receipt v2 migration

pub(super) fn run_matrix(args: super::input::MatrixArgs) -> molten::failures::Result<()> {
    crate::app::shared::safefs::validate_clean_state_root(&args.state_root)?;
    let receipts_path = super::io::validate_rising_tide_subdir(&args.state_root, super::input::RECEIPTS_SUBDIR)?;
    let now_unix_secs = match args.now_unix {
        Some(ts) => ts,
        None => crate::app::shared::safefs::current_unix_secs()?,
    };
    let expected_revs = parse_kv_pairs(&args.expected_revs, "expected-rev")?;
    let expected_gens = parse_kv_pairs(&args.expected_gens, "expected-gen")?;
    for (host, generation) in &expected_gens {
        molten::rising_tide::validate_blake3_hex(generation, molten_preserves_core::view::FieldLabel("expected-gen"))
            .map_err(|error| {
            crate::app::shared::safefs::invalid(format!("invalid expected-gen for host `{host}`: {error}"))
        })?;
    }
    let trusted_keys = resolve_trusted_pubkeys(&args.trusted_pubkeys)?;

    let (valid_receipts, tampered) = load_receipts(&receipts_path)?;
    let mut matrix = molten::rising_tide::project_fleet_capability_matrix_with_trusted_keys(
        &valid_receipts,
        &expected_revs,
        &expected_gens,
        now_unix_secs,
        &trusted_keys,
    );
    matrix.rejected_receipts.extend(tampered);
    debug_assert_eq!(matrix.evaluated_at_unix_secs, now_unix_secs, "matrix timestamp must match evaluation time");
    debug_assert!(!trusted_keys.is_empty(), "matrix evaluation requires non-empty trusted keys");

    if args.json {
        let rendered = serde_json::to_string_pretty(&matrix)
            .map_err(|error| crate::app::shared::safefs::invalid(format!("serialize matrix output: {error}")))?;
        println!("{rendered}");
    } else {
        println!(
            "rising-tide matrix evaluated_at={} rows={} cols={} rejected={}",
            matrix.evaluated_at_unix_secs,
            matrix.rows.len(),
            matrix.columns.len(),
            matrix.rejected_receipts.len()
        );
        for row in &matrix.rows {
            let states: Vec<String> = matrix
                .columns
                .iter()
                .map(|col| {
                    let state = row.cells.get(col).map(|cell| cell.state.as_str()).unwrap_or("not_recorded");
                    format!("{}={state}", col.as_str())
                })
                .collect();
            println!("  {:<12} {}", row.repo, states.join(" "));
        }
    }
    Ok(())
}

pub(super) fn run_promote_check(args: super::input::PromoteCheckArgs) -> molten::failures::Result<()> {
    crate::app::shared::safefs::validate_clean_state_root(&args.state_root)?;
    let receipts_path = super::io::validate_rising_tide_subdir(&args.state_root, super::input::RECEIPTS_SUBDIR)?;
    let now_unix_secs = match args.now_unix {
        Some(ts) => ts,
        None => crate::app::shared::safefs::current_unix_secs()?,
    };
    let expected_revs = parse_kv_pairs(&args.expected_revs, "expected-rev")?;
    let trusted_keys = resolve_trusted_pubkeys(&args.trusted_pubkeys)?;
    let break_glass: Option<molten::rising_tide::HardwareBreakGlass> = match args.break_glass {
        Some(path) => {
            crate::app::shared::safefs::validate_no_traversal_or_symlink_path(&path, "break_glass")?;
            Some(super::io::read_bounded_json(&path)?)
        }
        None => None,
    };

    let (valid_receipts, tampered) = load_receipts(&receipts_path)?;
    let mut verdict =
        molten::rising_tide::evaluate_world_promotion_with_trusted_keys(molten::rising_tide::PromotionEvalInput {
            candidate_gen: &args.candidate_gen,
            expected_repo_revs: &expected_revs,
            required_classes: &args.required_classes,
            receipts: &valid_receipts,
            now_unix_secs,
            hardware_break_glass: break_glass,
            trusted_pubkeys: &trusted_keys,
        });
    verdict.rejected_receipts.extend(tampered);
    debug_assert_eq!(
        verdict.candidate_generation_blake3, args.candidate_gen,
        "verdict must target requested candidate_gen"
    );
    debug_assert!(!trusted_keys.is_empty(), "promotion check requires non-empty trusted keys");

    let rendered = if args.json {
        serde_json::to_string_pretty(&verdict)
    } else {
        serde_json::to_string(&verdict)
    }
    .map_err(|error| crate::app::shared::safefs::invalid(format!("serialize promotion verdict: {error}")))?;
    println!("{rendered}");

    if verdict.allowed {
        Ok(())
    } else {
        Err(crate::app::shared::safefs::invalid(format!(
            "rising-tide world promotion denied for candidate {}: {}",
            verdict.candidate_generation_blake3,
            verdict.reasons.join("; ")
        )))
    }
}

fn load_receipts(
    dir: &std::path::Path,
) -> molten::failures::Result<(Vec<molten::rising_tide::RisingTideReceipt>, Vec<molten::rising_tide::RejectedReceipt>)>
{
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(crate::app::shared::safefs::invalid(format!(
                    "receipts directory `{}` must be a regular directory",
                    dir.display()
                )));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok((Vec::new(), Vec::new())),
        Err(error) => return Err(molten::failures::Failure::from(error)),
    }
    let mut paths = super::io::list_envelope_files(dir)?;
    paths.sort();

    let mut receipts = Vec::with_capacity(paths.len());
    let mut tampered = Vec::with_capacity(paths.len());
    for path in paths {
        let stem = path.file_stem().and_then(|s| s.to_str()).ok_or_else(|| {
            crate::app::shared::safefs::invalid(format!("non-UTF-8 receipt filename: {}", path.display()))
        })?;
        let raw_bytes = crate::app::shared::safefs::read_bounded_bytes(&path, "rising-tide receipt envelope")?;
        let (receipt, _envelope) =
            molten::rising_tide::decode_rising_tide_receipt_envelope(&raw_bytes).map_err(|error| {
                crate::app::shared::safefs::invalid(format!(
                    "decode rising-tide receipt envelope `{}`: {error}",
                    path.display()
                ))
            })?;
        let actual_blake3 = receipt.receipt_blake3();
        if actual_blake3 != stem {
            tampered.push(molten::rising_tide::RejectedReceipt {
                receipt_blake3: actual_blake3.clone(),
                repo: receipt.repo,
                host: receipt.host,
                provenance_class: receipt.provenance_class,
                reason: molten::rising_tide::ReceiptRejectionReason::TamperedContentHash,
                detail: format!(
                    "receipt envelope `{stem}.preserves` content hash `{actual_blake3}` does not match filename"
                ),
            });
            continue;
        }
        receipts.push(receipt);
    }
    debug_assert!(
        receipts.iter().all(|r| !r.receipt_blake3().is_empty()),
        "loaded receipts must have non-empty digest"
    );
    debug_assert!(tampered.iter().all(|t| !t.detail.is_empty()), "rejected receipts must carry detail");
    Ok((receipts, tampered))
}

struct FlagName<'a>(&'a str);

fn parse_single_kv_pair(item: &str, flag: FlagName<'_>) -> molten::failures::Result<(String, String)> {
    let flag_name = flag.0;
    let Some((key, value)) = item.split_once('=') else {
        return Err(crate::app::shared::safefs::invalid(format!("invalid --{flag_name} `{item}`: expected KEY=VALUE")));
    };
    if key.trim().is_empty() || value.trim().is_empty() {
        return Err(crate::app::shared::safefs::invalid(format!(
            "invalid --{flag_name} `{item}`: key and value must not be empty"
        )));
    }
    Ok((key.to_owned(), value.to_owned()))
}

fn parse_kv_pairs(
    raw_items: &[String],
    flag_name: &str,
) -> molten::failures::Result<std::collections::BTreeMap<String, String>> {
    const MAX_CLI_KV_PAIRS: usize = 256;
    let mut map = std::collections::BTreeMap::new();
    for item in raw_items {
        if map.len() >= MAX_CLI_KV_PAIRS {
            return Err(crate::app::shared::safefs::invalid(format!(
                "--{flag_name} exceeds {MAX_CLI_KV_PAIRS} pair bound"
            )));
        }
        let (key, value) = parse_single_kv_pair(item, FlagName(flag_name))?;
        map.insert(key, value);
    }
    Ok(map)
}

fn resolve_trusted_pubkeys(raw_keys: &[String]) -> molten::failures::Result<Vec<ed25519_dalek::VerifyingKey>> {
    let hex_keys: Vec<String> = if raw_keys.is_empty() {
        molten::daemon_core::load_operator_trusted_ed25519_public_keys().map_err(|error| {
            crate::app::shared::safefs::invalid(format!(
                "rising-tide requires --trusted-pubkey, {}, or {}: {error}",
                molten::daemon_core::TRUSTED_SOURCE_GATE_PUBKEYS_ENV,
                molten::daemon_core::DEFAULT_TRUSTED_SOURCE_GATE_PUBKEYS_FILE,
            ))
        })?
    } else {
        raw_keys.to_vec()
    };
    if hex_keys.is_empty() {
        return Err(crate::app::shared::safefs::invalid("rising-tide trusted pubkeys allowlist must be non-empty"));
    }
    let mut keys = Vec::with_capacity(hex_keys.len());
    for raw in &hex_keys {
        let key = molten::rising_tide::parse_verifying_key_id(raw)
            .map_err(|error| crate::app::shared::safefs::invalid(format!("invalid trusted pubkey `{raw}`: {error}")))?;
        keys.push(key);
    }
    debug_assert_eq!(keys.len(), hex_keys.len(), "parsed verifying keys must match input count");
    debug_assert!(!keys.is_empty(), "resolved trusted pubkeys must be non-empty");
    Ok(keys)
}
