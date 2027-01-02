//! Fail-closed GC plan safety checks, host generation-fence tracking, and claim receipt
//! persistence.

struct GcStateDirs {
    leases: std::path::PathBuf,
    fences: std::path::PathBuf,
    receipts: std::path::PathBuf,
}

fn prepare_gc_state_dirs(
    args: &super::input::GcPlanCheckArgs,
) -> molten::failures::Result<(GcStateDirs, Option<std::fs::File>)> {
    crate::app::shared::safefs::validate_clean_state_root(&args.state_root)?;
    molten::mantle_coord::validate_safe_stem(&args.host, molten_preserves_core::view::FieldLabel("host"))
        .map_err(|error| crate::app::shared::safefs::invalid(format!("{error}")))?;
    let leases = super::io::validate_state_subdir(&args.state_root, super::input::LEASES_SUBDIR)?;
    let fences = super::io::validate_state_subdir(&args.state_root, super::input::GC_FENCES_SUBDIR)?;
    let receipts = super::io::validate_state_subdir(&args.state_root, super::input::GC_RECEIPTS_SUBDIR)?;
    let lock = if args.claim {
        let coord_dir = args.state_root.join(super::input::MANTLE_COORD_DIR);
        std::fs::create_dir_all(&coord_dir).map_err(molten::failures::Failure::from)?;
        super::io::validate_state_subdir(&args.state_root, super::input::LEASES_SUBDIR)?;
        super::io::validate_state_subdir(&args.state_root, super::input::GC_FENCES_SUBDIR)?;
        super::io::validate_state_subdir(&args.state_root, super::input::GC_RECEIPTS_SUBDIR)?;
        Some(super::io::acquire_state_lock(&args.state_root)?)
    } else {
        None
    };
    debug_assert_eq!(lock.is_some(), args.claim, "state lock presence must match claim mode");
    debug_assert!(leases.starts_with(&args.state_root), "leases dir must be under state_root");
    Ok((
        GcStateDirs {
            leases,
            fences,
            receipts,
        },
        lock,
    ))
}

fn evaluate_gc_plan_envelope(
    args: &super::input::GcPlanCheckArgs,
    leases_dir: &std::path::Path,
    current_fence: u64,
) -> molten::failures::Result<molten::mantle_coord::MantleGcEnvelopeReceipt> {
    let lease_envelopes = super::hold::load_lease_envelopes(leases_dir)?;
    let submitted_fence = args.generation_fence.unwrap_or(current_fence);
    let mut protected_paths: Vec<String> =
        molten::mantle_coord::DEFAULT_PROTECTED_TCB_PATHS.iter().map(|path| String::from(*path)).collect();
    protected_paths.extend(args.protected_paths.iter().cloned());

    let plan_digest_blake3 =
        super::io::parse_optional_b3_digest(&args.plan_digest, super::io::DigestField("plan_digest"))?;
    let plan = molten::mantle_coord::MantleGcPlan {
        host: args.host.clone(),
        store_dir: args.store_dir.clone(),
        plan_digest_blake3,
        evict_paths: args.evict_paths.clone(),
        generation_fence: submitted_fence,
        fabric_time_ms: args.now_ms,
        override_reason: args.override_reason.clone(),
        non_claims: args.non_claims.clone(),
    };

    let plan_envelope = molten::mantle_coord::encode_gc_plan_envelope(&plan)
        .map_err(|error| crate::app::shared::safefs::invalid(format!("encode GC plan v2 envelope: {error}")))?;
    debug_assert!(!plan_envelope.canonical_bytes().is_empty(), "encoded GC plan envelope must be non-empty");
    debug_assert!(protected_paths.len() >= args.protected_paths.len(), "protected paths must include caller paths");
    let lease_slices: Vec<&[u8]> = lease_envelopes.iter().map(|(_, bytes)| bytes.as_slice()).collect();
    molten::mantle_coord::evaluate_gc_plan_envelope_safety(&molten::mantle_coord::MantleGcEnvelopeRequest {
        plan_envelope_bytes: plan_envelope.canonical_bytes(),
        lease_envelope_bytes: &lease_slices,
        flake_replay_index_envelope_bytes: None,
        required_min_fence: current_fence,
        candidate_roots: &args.candidate_roots,
        protected_paths: &protected_paths,
    })
    .map_err(|error| crate::app::shared::safefs::invalid(format!("mantle GC plan envelope evaluation failed: {error}")))
}

pub(super) fn run_gc_plan_check(args: super::input::GcPlanCheckArgs) -> molten::failures::Result<()> {
    let (dirs, _lock) = prepare_gc_state_dirs(&args)?;
    let current_fence = load_host_fence(&dirs.fences, &args.host)?;
    let envelope_receipt = evaluate_gc_plan_envelope(&args, &dirs.leases, current_fence)?;

    let (claimed, fence_path, receipt_path) = if args.claim && envelope_receipt.decision.is_allowed() {
        let claim_ctx = GcClaimWriteContext {
            state_root: &args.state_root,
            fences_dir: &dirs.fences,
            receipts_dir: &dirs.receipts,
            host: &args.host,
            now_ms: args.now_ms,
        };
        persist_gc_claim(&claim_ctx, &envelope_receipt)?
    } else {
        (false, None, None)
    };
    debug_assert_eq!(claimed, fence_path.is_some(), "claimed GC plan must record fence_path");
    debug_assert_eq!(claimed, receipt_path.is_some(), "claimed GC plan must record receipt_path");

    let output = super::input::GcPlanCheckOutput {
        envelope_encoding: molten_preserves_core::kamacite_v2::KAMACITE_PRESERVES_FORMAT_V2,
        envelope_digest_blake3: envelope_receipt.decision_envelope.envelope_digest().as_hex().to_owned(),
        claimed,
        fence_path,
        receipt_path,
        result: envelope_receipt.decision,
    };
    print_gc_decision(&output, args.json)?;

    match &output.result {
        molten::mantle_coord::GcSafetyDecision::Allow { .. } => Ok(()),
        molten::mantle_coord::GcSafetyDecision::Deny { host, reason, .. } => {
            Err(crate::app::shared::safefs::invalid(format!("mantle GC plan denied for host `{host}`: {reason}")))
        }
    }
}

struct GcClaimWriteContext<'a> {
    state_root: &'a std::path::Path,
    fences_dir: &'a std::path::Path,
    receipts_dir: &'a std::path::Path,
    host: &'a str,
    now_ms: u64,
}

fn persist_gc_claim(
    ctx: &GcClaimWriteContext<'_>,
    receipt: &molten::mantle_coord::MantleGcEnvelopeReceipt,
) -> molten::failures::Result<(bool, Option<String>, Option<String>)> {
    let molten::mantle_coord::GcSafetyDecision::Allow {
        generation_fence,
        decision_digest_blake3,
        plan_digest_blake3,
        ..
    } = &receipt.decision
    else {
        return Ok((false, None, None));
    };

    std::fs::create_dir_all(ctx.receipts_dir).map_err(molten::failures::Failure::from)?;
    std::fs::create_dir_all(ctx.fences_dir).map_err(molten::failures::Failure::from)?;
    super::io::validate_state_subdir(ctx.state_root, super::input::GC_RECEIPTS_SUBDIR)?;
    super::io::validate_state_subdir(ctx.state_root, super::input::GC_FENCES_SUBDIR)?;

    // Validate both target paths and persist the immutable GC decision receipt BEFORE bumping the
    // host fence so a bad or symlinked receipt target can never advance `generation_fence`.
    let decision_receipt_path = ctx.receipts_dir.join(format!("{decision_digest_blake3}.preserves"));
    let host_fence_path = ctx.fences_dir.join(format!("{}.preserves", ctx.host));
    super::io::check_optional_regular_file(&decision_receipt_path, "GC decision receipt")?;
    super::io::check_optional_regular_file(&host_fence_path, "host GC fence")?;

    crate::app::shared::safefs::write_atomic(&decision_receipt_path, receipt.decision_envelope.canonical_bytes())?;

    let fence_state = super::input::HostGcFenceState {
        schema: String::from(super::input::HOST_GC_FENCE_SCHEMA),
        host: ctx.host.to_owned(),
        generation_fence: *generation_fence,
        last_plan_digest_blake3: plan_digest_blake3.clone(),
        last_decision_digest_blake3: decision_digest_blake3.clone(),
        updated_at_ms: ctx.now_ms,
    };
    let fence_envelope = super::io::encode_host_gc_fence_envelope(&fence_state)?;
    crate::app::shared::safefs::write_atomic(&host_fence_path, fence_envelope.canonical_bytes())?;
    debug_assert!(decision_receipt_path.exists(), "GC decision receipt must exist after atomic write");
    debug_assert!(host_fence_path.exists(), "host GC fence must exist after atomic write");

    Ok((true, Some(host_fence_path.display().to_string()), Some(decision_receipt_path.display().to_string())))
}

fn print_gc_decision(output: &super::input::GcPlanCheckOutput, as_json: bool) -> molten::failures::Result<()> {
    debug_assert!(!output.envelope_encoding.is_empty(), "GC decision output must include envelope_encoding");
    debug_assert!(!output.envelope_digest_blake3.is_empty(), "GC decision output must include envelope digest");
    if as_json {
        let rendered = serde_json::to_string_pretty(output)
            .map_err(|error| crate::app::shared::safefs::invalid(format!("serialize gc-plan-check output: {error}")))?;
        println!("{rendered}");
        return Ok(());
    }
    match &output.result {
        molten::mantle_coord::GcSafetyDecision::Allow {
            host,
            generation_fence,
            decision_digest_blake3,
            ..
        } => println!(
            "mantle-coord gc-plan-check allow host={host} fence={generation_fence} claimed={} digest={decision_digest_blake3}",
            output.claimed
        ),
        molten::mantle_coord::GcSafetyDecision::Deny {
            host,
            conflicting_paths,
            reason,
            ..
        } => println!(
            "mantle-coord gc-plan-check deny host={host} conflicts={} reason={reason}",
            conflicting_paths.len()
        ),
    }
    Ok(())
}

pub(super) fn load_host_fence(fences_dir: &std::path::Path, host: &str) -> molten::failures::Result<u64> {
    let legacy_json_path = fences_dir.join(format!("{host}.json"));
    if std::fs::symlink_metadata(&legacy_json_path).is_ok() {
        return Err(crate::app::shared::safefs::invalid(format!(
            "legacy JSON host GC fence `{}` is rejected fail-closed; expected canonical \
             kamacite-preserves-packed-canonical-v2 `{host}.preserves` vein_envelope",
            legacy_json_path.display()
        )));
    }
    let fence_path = fences_dir.join(format!("{host}.preserves"));
    match std::fs::symlink_metadata(&fence_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(crate::app::shared::safefs::invalid(format!(
                    "host GC fence `{}` must be a regular file, not a symlink",
                    fence_path.display()
                )));
            }
            let raw_bytes = crate::app::shared::safefs::read_bounded_bytes(&fence_path, "host GC fence envelope")?;
            let (state, _envelope) = super::io::decode_host_gc_fence_envelope(&raw_bytes)?;
            if state.schema != super::input::HOST_GC_FENCE_SCHEMA {
                return Err(crate::app::shared::safefs::invalid(format!(
                    "host GC fence `{}` has invalid schema `{}`",
                    fence_path.display(),
                    state.schema
                )));
            }
            if state.host != host {
                return Err(crate::app::shared::safefs::invalid(format!(
                    "host GC fence `{host}.preserves` host `{}` does not match filename stem",
                    state.host
                )));
            }
            if state.generation_fence == 0 {
                return Err(crate::app::shared::safefs::invalid(format!(
                    "host GC fence `{}` must have non-zero generation_fence",
                    fence_path.display()
                )));
            }
            molten::mantle_coord::validate_blake3_hex(
                &state.last_plan_digest_blake3,
                molten_preserves_core::view::FieldLabel("last_plan_digest_blake3"),
            )
            .map_err(|error| {
                crate::app::shared::safefs::invalid(format!(
                    "host GC fence `{}` invalid: {error}",
                    fence_path.display()
                ))
            })?;
            molten::mantle_coord::validate_blake3_hex(
                &state.last_decision_digest_blake3,
                molten_preserves_core::view::FieldLabel("last_decision_digest_blake3"),
            )
            .map_err(|error| {
                crate::app::shared::safefs::invalid(format!(
                    "host GC fence `{}` invalid: {error}",
                    fence_path.display()
                ))
            })?;
            debug_assert!(state.generation_fence > 0, "validated host fence must be non-zero");
            debug_assert_eq!(state.host, host, "validated host fence must match requested host");
            Ok(state.generation_fence)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(0),
        Err(error) => Err(molten::failures::Failure::from(error)),
    }
}
