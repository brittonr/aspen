//! Flake-Replay / Debug-Snapshot recording and filtered index listing.

pub(super) fn run_replay_record(args: super::input::ReplayRecordArgs) -> molten::failures::Result<()> {
    crate::app::shared::safefs::validate_clean_state_root(&args.state_root)?;
    molten::mantle_coord::validate_safe_stem(&args.replay_id, molten_preserves_core::view::FieldLabel("replay_id"))
        .map_err(|error| crate::app::shared::safefs::invalid(format!("{error}")))?;

    let non_claims = if args.non_claims.is_empty() {
        vec![String::from(super::input::DEFAULT_REPLAY_NON_CLAIM)]
    } else {
        args.non_claims
    };

    let bundle_blake3 =
        super::io::parse_optional_b3_digest(&args.bundle_blake3, super::io::DigestField("bundle_blake3"))?;
    let record = molten::mantle_coord::FlakeReplayRecord {
        replay_id: args.replay_id,
        schema: args.schema,
        host: args.host,
        repo: args.repo,
        rev: args.rev,
        target: args.target,
        bundle_blake3,
        iroh_blob_ticket: args.ticket,
        fabric_time_ms: args.now_ms,
        non_claims,
    };
    let envelope = molten::mantle_coord::encode_flake_replay_record_envelope(&record)
        .map_err(|error| crate::app::shared::safefs::invalid(format!("invalid flake-replay record: {error}")))?;

    let replays_dir = super::io::validate_state_subdir(&args.state_root, super::input::REPLAYS_SUBDIR)?;
    std::fs::create_dir_all(&replays_dir).map_err(molten::failures::Failure::from)?;
    super::io::validate_state_subdir(&args.state_root, super::input::REPLAYS_SUBDIR)?;
    let _lock = super::io::acquire_state_lock(&args.state_root)?;

    let record_path = replays_dir.join(format!("{}.preserves", record.replay_id));
    write_replay_if_absent_or_identical(&record_path, &record, envelope.canonical_bytes())?;

    let record_digest_blake3 = record.record_digest_blake3();
    debug_assert!(!record_digest_blake3.is_empty(), "replay record digest must be non-empty");
    debug_assert!(!record.non_claims.is_empty(), "replay record must include non-claims");
    if args.json {
        let output = super::input::ReplayRecordOutput {
            envelope_encoding: molten_preserves_core::kamacite_v2::KAMACITE_PRESERVES_FORMAT_V2,
            envelope_digest_blake3: envelope.envelope_digest().as_hex().to_owned(),
            path: record_path.display().to_string(),
            record_digest_blake3,
            record,
        };
        let rendered = serde_json::to_string_pretty(&output)
            .map_err(|error| crate::app::shared::safefs::invalid(format!("serialize replay-record output: {error}")))?;
        println!("{rendered}");
    } else {
        println!(
            "mantle-coord replay-record replay_id={} schema={} host={} repo={} digest={record_digest_blake3} path={}",
            record.replay_id,
            record.schema,
            record.host,
            record.repo,
            record_path.display()
        );
    }
    Ok(())
}

fn write_replay_if_absent_or_identical(
    record_path: &std::path::Path,
    record: &molten::mantle_coord::FlakeReplayRecord,
    canonical_envelope_bytes: &[u8],
) -> molten::failures::Result<()> {
    match std::fs::symlink_metadata(record_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(crate::app::shared::safefs::invalid(format!(
                    "replay record path `{}` must be a regular file, not a symlink",
                    record_path.display()
                )));
            }
            let raw_bytes =
                crate::app::shared::safefs::read_bounded_bytes(record_path, "flake-replay record envelope")?;
            let (existing, _env) =
                molten::mantle_coord::decode_flake_replay_record_envelope(&raw_bytes).map_err(|error| {
                    crate::app::shared::safefs::invalid(format!(
                        "existing replay envelope `{}` invalid: {error}",
                        record_path.display()
                    ))
                })?;
            if existing != *record {
                return Err(crate::app::shared::safefs::invalid(format!(
                    "conflicting replay record already exists for replay_id `{}`",
                    record.replay_id
                )));
            }
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            crate::app::shared::safefs::write_atomic(record_path, canonical_envelope_bytes)
        }
        Err(error) => Err(molten::failures::Failure::from(error)),
    }
}

pub(super) fn run_replay_list(args: super::input::ReplayListArgs) -> molten::failures::Result<()> {
    crate::app::shared::safefs::validate_clean_state_root(&args.state_root)?;
    let replays_dir = super::io::validate_state_subdir(&args.state_root, super::input::REPLAYS_SUBDIR)?;
    let loaded = load_replays(&replays_dir)?;
    let index = molten::mantle_coord::FlakeReplayIndex::from_records(loaded)
        .map_err(|error| crate::app::shared::safefs::invalid(format!("build flake-replay index: {error}")))?;
    let index_envelope = molten::mantle_coord::encode_flake_replay_index_envelope(&index).map_err(|error| {
        crate::app::shared::safefs::invalid(format!("encode flake-replay index v2 envelope: {error}"))
    })?;
    let filtered: Vec<molten::mantle_coord::FlakeReplayRecord> =
        index.filter(args.repo.as_deref(), args.host.as_deref()).into_iter().cloned().collect();
    let index_digest_blake3 = index.index_digest_blake3();
    debug_assert!(!index_digest_blake3.is_empty(), "replay index digest must be non-empty");
    debug_assert!(!index.schema.is_empty(), "replay index schema must be non-empty");

    if args.json {
        let output = super::input::ReplayListOutput {
            envelope_encoding: molten_preserves_core::kamacite_v2::KAMACITE_PRESERVES_FORMAT_V2,
            envelope_digest_blake3: index_envelope.envelope_digest().as_hex().to_owned(),
            schema: index.schema,
            count: filtered.len(),
            index_digest_blake3,
            records: filtered,
        };
        let rendered = serde_json::to_string_pretty(&output)
            .map_err(|error| crate::app::shared::safefs::invalid(format!("serialize replay-list output: {error}")))?;
        println!("{rendered}");
    } else {
        println!("mantle-coord replay-list count={} index_digest={index_digest_blake3}", filtered.len());
        for item in &filtered {
            println!(
                "  {} schema={} host={} repo={} rev={} target={} bundle={} ticket={}",
                item.replay_id,
                item.schema,
                item.host,
                item.repo,
                item.rev,
                item.target,
                item.bundle_blake3,
                item.iroh_blob_ticket
            );
        }
    }
    Ok(())
}

fn load_replays(dir: &std::path::Path) -> molten::failures::Result<Vec<molten::mantle_coord::FlakeReplayRecord>> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(crate::app::shared::safefs::invalid(format!(
                    "replays directory `{}` must be a regular directory",
                    dir.display()
                )));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(molten::failures::Failure::from(error)),
    }
    let mut paths = super::io::list_envelope_files(dir)?;
    paths.sort();
    let mut records = Vec::with_capacity(paths.len());
    let mut seen_ids = std::collections::BTreeSet::new();
    for path in paths {
        let stem = path.file_stem().and_then(|s| s.to_str()).ok_or_else(|| {
            crate::app::shared::safefs::invalid(format!("non-UTF-8 replay filename: {}", path.display()))
        })?;
        let raw_bytes = crate::app::shared::safefs::read_bounded_bytes(&path, "flake-replay record envelope")?;
        let (record, _env) =
            molten::mantle_coord::decode_flake_replay_record_envelope(&raw_bytes).map_err(|error| {
                crate::app::shared::safefs::invalid(format!("invalid replay envelope `{stem}.preserves`: {error}"))
            })?;
        if record.replay_id != stem {
            return Err(crate::app::shared::safefs::invalid(format!(
                "replay file `{stem}.preserves` replay_id `{}` does not match filename stem",
                record.replay_id
            )));
        }
        if !seen_ids.insert(record.replay_id.clone()) {
            return Err(crate::app::shared::safefs::invalid(format!(
                "duplicate replay_id `{}` in replays directory",
                record.replay_id
            )));
        }
        records.push(record);
    }
    debug_assert_eq!(records.len(), seen_ids.len(), "loaded replays must have unique replay_ids");
    debug_assert!(records.iter().all(|record| !record.replay_id.is_empty()), "loaded replays must have non-empty ids");
    Ok(records)
}
