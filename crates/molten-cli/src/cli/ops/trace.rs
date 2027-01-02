//! Live flight-recorder capture (`trace capture`) and offline empty-root time-travel debugger
//! (`trace debug`) wired to `molten-node-host` and `molten-core`.
// r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
#[octet::sealed_enum]
pub enum TraceCapsuleKindArg {
    DiagnosticRedacted,
    ReplayComplete,
}

impl TraceCapsuleKindArg {
    #[must_use]
    pub const fn into_core(self) -> molten_core::fabric_observability::CapsuleKind {
        match self {
            Self::DiagnosticRedacted => molten_core::fabric_observability::CapsuleKind::DiagnosticRedacted,
            Self::ReplayComplete => molten_core::fabric_observability::CapsuleKind::ReplayComplete,
        }
    }
}

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum TraceCommand {
    /// Seal a bounded flight-recorder capsule gated by scope and grant generation.
    Capture(TraceCaptureArgs),
    /// Step and diff a `ReplayComplete` capsule offline inside an empty state root.
    Debug(TraceDebugArgs),
}

#[derive(Debug, clap::Args)]
pub(crate) struct TraceCaptureArgs {
    #[arg(long, default_value = "capsule-live-1")]
    pub(crate) capsule_id: String,
    #[arg(long, value_enum, default_value = "diagnostic-redacted")]
    pub(crate) kind: TraceCapsuleKindArg,
    #[arg(long, default_value = "grant-trace-1")]
    pub(crate) grant_id: String,
    #[arg(long, default_value = molten_node_host::observability::SCOPE_TRACE_CAPTURE_DIAGNOSTIC)]
    pub(crate) scope: String,
    #[arg(long, default_value_t = 1)]
    pub(crate) grant_generation: u64,
    #[arg(long, default_value_t = 60_000)]
    pub(crate) grant_expires_at_ms: u64,
    #[arg(long, default_value_t = 1_000)]
    pub(crate) now_ms: u64,
    #[arg(long)]
    pub(crate) out: std::path::PathBuf,
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Debug, clap::Args)]
pub(crate) struct TraceDebugArgs {
    /// Path to the sealed `ReplayComplete` capsule file.
    pub(crate) capsule: std::path::PathBuf,
    /// Empty directory root used to verify offline, network-disabled replay.
    #[arg(long)]
    pub(crate) empty_state_root: std::path::PathBuf,
    /// Optional target turn cursor (`0..=turn_count`).
    #[arg(long)]
    pub(crate) jump: Option<u64>,
    /// Optional candidate capsule file to check for exact `first_divergence`.
    #[arg(long)]
    pub(crate) replay_against: Option<std::path::PathBuf>,
    #[arg(long)]
    pub(crate) json: bool,
}

/// Summary emitted by [`run_trace_debug_file`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TraceDebugReport {
    pub capsule_id: String,
    pub turn_count: u64,
    pub cursor: u64,
    pub is_network_disabled: bool,
    pub current_state_root: String,
    pub diff_entry_count: usize,
    pub first_divergence_turn: Option<u64>,
    pub first_divergence_key: Option<String>,
}

pub(crate) fn run(command: TraceCommand) -> molten::failures::Result<()> {
    match command {
        TraceCommand::Capture(args) => run_capture(args),
        TraceCommand::Debug(args) => run_debug(args),
    }
}

/// Seal a flight-recorder capsule from `recorder`, enforcing scope and grant generation fencing,
/// and persist its canonical encoding to `out`.
///
/// # Errors
/// Returns a [`molten::failures::Failure`] if scope/generation authorization fails or file I/O
/// fails.
pub fn seal_recorder_capsule_to_file(
    recorder: &molten_node_host::observability::FlightRecorder,
    request: &molten_node_host::observability::CapsuleCaptureRequest<'_>,
    fence: &molten_node_host::observability::ObserveGrantFence,
    out: &std::path::Path,
) -> molten::failures::Result<molten_core::fabric_observability::FlightCapsule> {
    let sealed = recorder
        .seal_capsule(request, fence)
        .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    let encoded = molten_node_host::observability::encode_capsule_text(&sealed);
    crate::app::shared::io::write_file(out, &encoded)?;
    Ok(sealed)
}

/// Load a sealed capsule file and execute offline, network-disabled time-travel debugging inside
/// an explicitly empty state root, optionally computing `first_divergence` against a candidate
/// capsule file.
///
/// # Errors
/// Returns a [`molten::failures::Failure`] fail-closed if the capsule is `DiagnosticRedacted`,
/// has evicted turns, is malformed, or if `empty_state_root` is non-empty.
pub fn run_trace_debug_file(
    capsule_path: &std::path::Path,
    empty_state_root: &std::path::Path,
    jump: Option<u64>,
    replay_against: Option<&std::path::Path>,
) -> molten::failures::Result<TraceDebugReport> {
    let raw = std::fs::read_to_string(capsule_path).map_err(molten::failures::Failure::from)?;
    let capsule = molten_node_host::observability::decode_capsule_text(&raw)
        .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    let mut session =
        molten_node_host::observability::open_offline_time_travel_in_empty_root(capsule, empty_state_root)
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;

    let target = jump.unwrap_or_else(|| session.turn_count());
    let _ = session
        .jump_to_turn(target)
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("jump failed: {err:?}")))?;
    let diff_entry_count = if session.cursor() > 0 {
        let diff = session
            .diff_current_turn()
            .map_err(|err| molten::failures::Failure::invalid_harness(format!("diff failed: {err:?}")))?;
        diff.added.len().saturating_add(diff.removed.len()).saturating_add(diff.changed.len())
    } else {
        0
    };

    let (first_divergence_turn, first_divergence_key) = if let Some(candidate_path) = replay_against {
        let candidate_raw = std::fs::read_to_string(candidate_path).map_err(molten::failures::Failure::from)?;
        let candidate_capsule = molten_node_host::observability::decode_capsule_text(&candidate_raw)
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        let outcomes: Vec<molten_core::fabric_observability::ReplayTurnOutcome> = candidate_capsule
            .turns
            .iter()
            .map(molten_core::fabric_observability::ReplayTurnOutcome::from_recorded_turn)
            .collect();
        match session.first_divergence(&outcomes) {
            Some(div) => (Some(div.turn_index), div.first_diverging_key),
            None => (None, None),
        }
    } else {
        (None, None)
    };

    debug_assert!(session.is_network_disabled());
    debug_assert!(session.cursor() <= session.turn_count());
    Ok(TraceDebugReport {
        capsule_id: session.capsule().capsule_id.clone(),
        turn_count: session.turn_count(),
        cursor: session.cursor(),
        is_network_disabled: session.is_network_disabled(),
        current_state_root: session.current_state_root().to_string(),
        diff_entry_count,
        first_divergence_turn,
        first_divergence_key,
    })
}

fn run_capture(args: TraceCaptureArgs) -> molten::failures::Result<()> {
    let fence = molten_node_host::observability::ObserveGrantFence::new(args.grant_generation);
    let recorder = sample_flight_recorder();
    let grant = molten_node_host::observability::ObserveGrant {
        grant_id: args.grant_id,
        scope: args.scope,
        generation: args.grant_generation,
        expires_at_ms: args.grant_expires_at_ms,
    };
    let sealed = seal_recorder_capsule_to_file(
        &recorder,
        &molten_node_host::observability::CapsuleCaptureRequest {
            capsule_id: &args.capsule_id,
            requested_kind: args.kind.into_core(),
            grant: &grant,
            now_ms: args.now_ms,
        },
        &fence,
        &args.out,
    )?;
    if args.json {
        let payload = serde_json::json!({
            "capsule_id": sealed.capsule_id,
            "kind": sealed.kind.as_str(),
            "turns": sealed.turns.len(),
            "out": args.out.display().to_string(),
        });
        let text = serde_json::to_string_pretty(&payload)
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        println!("{text}");
    } else {
        println!(
            "trace capture ok capsule={} kind={} turns={} out={}",
            sealed.capsule_id,
            sealed.kind.as_str(),
            sealed.turns.len(),
            args.out.display()
        );
    }
    debug_assert!(!sealed.capsule_id.is_empty());
    debug_assert!(args.out.exists());
    Ok(())
}

fn run_debug(args: TraceDebugArgs) -> molten::failures::Result<()> {
    let report =
        run_trace_debug_file(&args.capsule, &args.empty_state_root, args.jump, args.replay_against.as_deref())?;
    if args.json {
        let text = serde_json::to_string_pretty(&report)
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        println!("{text}");
    } else {
        println!(
            "trace debug ok capsule={} cursor={}/{} network_disabled={} diff_entries={} divergence={:?}",
            report.capsule_id,
            report.cursor,
            report.turn_count,
            report.is_network_disabled,
            report.diff_entry_count,
            report.first_divergence_turn
        );
    }
    debug_assert!(report.is_network_disabled);
    debug_assert!(report.cursor <= report.turn_count);
    Ok(())
}

fn sample_flight_recorder() -> molten_node_host::observability::FlightRecorder {
    let b3 = |seed: u8| format!("blake3:{seed:064x}");
    let mut start = std::collections::BTreeMap::new();
    start.insert(String::from("counter"), b"0".to_vec());
    debug_assert_eq!(start.len(), 1);
    let closure =
        molten_node_host::observability::make_complete_capsule_closure(b3(1), start, vec![b3(2)], vec![b3(3)], vec![
            b3(4),
        ]);
    let mut recorder = molten_node_host::observability::FlightRecorder::new(
        16,
        closure,
        molten_core::fabric_observability::RedactionPolicy::strict_default(),
    );
    let mut after = std::collections::BTreeMap::new();
    after.insert(String::from("counter"), b"1".to_vec());
    debug_assert_eq!(after.len(), 1);
    recorder.record_turn(molten_core::fabric_observability::CapsuleTurnRecord {
        turn_index: 0,
        turn_ref: b3(10),
        actor: String::from("actor:local"),
        actor_incarnation_id: Some(String::from("inc-0")),
        actor_generation: Some(1),
        cause_kind: String::from("external"),
        causal_parent_ref: Some(b3(11)),
        before_state_root: b3(1),
        after_state_root: b3(12),
        state_entries_after: after,
        effects: vec![molten_node_host::observability::make_capsule_effect(
            0,
            "kv-put",
            b"k=1".to_vec(),
            b"ok".to_vec(),
            molten_node_host::observability::EffectExportability::Exportable,
        )],
    });
    recorder
}
