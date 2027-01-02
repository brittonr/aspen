//! The recorded source world: its committed turns captured commit by commit,
//! the transition trace over them and the observation boundary they reached.

const STEP_SCHEMA_LABEL: &str = "molten.runtime-step.v1";

/// The recorded world: its commits in the source node store and its trace.
pub(super) struct Recording {
    pub(super) store: crate::world_commit::LocalRevisionArchive,
    pub(super) initial: super::super::runtime::CommittedState,
    pub(super) commits: Vec<crate::world_commit::CanonicalRevision>,
    pub(super) trace: molten_core::world_replay::PlaybackTransitionTrail,
    pub(super) inputs: std::collections::BTreeMap<String, crate::engine::RuntimeStep>,
}

pub(super) fn step_schema_ref() -> String {
    super::super::runtime::reference(STEP_SCHEMA_LABEL)
}

pub(super) fn record(source: &crate::node_state::DirectoryRoot) -> crate::failures::Result<Recording> {
    let mut store = super::super::runtime::commit_store(source)?;
    let initial = super::super::runtime::CommittedState::committed();
    let mut world = initial.clone();
    let (initial_commit, _) = super::super::runtime::capture(&mut store, &world, Vec::new())?;
    let profile = super::super::runtime::logical_profile()?;
    let replay_profile = molten_core::world_replay::PlaybackProfile {
        kind: molten_core::world_replay::PlaybackProfileKind::Logical,
        profile_ref: profile.profile_ref.clone(),
        cohort_ref: None,
        snapshot_descriptor_ref: None,
    };
    let mut commits = vec![initial_commit];
    let recorded_inputs = super::super::runtime::replay_inputs();
    let mut steps = Vec::with_capacity(recorded_inputs.len());
    let mut inputs = Vec::with_capacity(recorded_inputs.len());
    for (position, input) in (0_u64..).zip(recorded_inputs) {
        let parent = commits
            .last()
            .map(|commit| commit.commit_ref.clone())
            .ok_or_else(|| super::super::invalid("recording lost its parent commit"))?;
        world.apply(&input);
        let (successor, _) = super::super::runtime::capture(&mut store, &world, vec![parent.clone()])?;
        let input_bytes = molten_preserves_core::writer::encode_canonical(&input.to_value());
        let input_ref = input.step_ref();
        steps.push(molten_core::world_replay::PlaybackTransitionStep {
            position,
            expected_parent: parent,
            input: molten_core::world_replay::PlaybackTransitionInput {
                kind: molten_core::world_replay::PlaybackTransitionInputKind::Command,
                input_ref: input_ref.clone(),
                schema_ref: step_schema_ref(),
                length_bytes: u64::try_from(input_bytes.len())
                    .map_err(|_| super::super::invalid("replay input length exceeds u64"))?,
            },
            profile_ref: profile.profile_ref.clone(),
            expected_successor: successor.commit_ref.clone(),
        });
        inputs.push((input_ref, input));
        commits.push(successor);
    }
    let mut trace = molten_core::world_replay::PlaybackTransitionTrail {
        schema: molten_core::world_replay::WORLD_TRANSITION_TRACE_SCHEMA.to_string(),
        trace_ref: String::new(),
        initial_commit: commits[0].commit_ref.clone(),
        profile: replay_profile,
        steps,
    };
    trace.trace_ref = molten_core::world_replay::identify_playback_transition_trace(&trace)
        .map_err(|issue| super::super::invalid(format!("world transition trace identity: {issue:?}")))?;
    debug_assert!(!trace.trace_ref.is_empty());
    debug_assert_eq!(commits.len(), trace.steps.len().saturating_add(1));
    Ok(Recording {
        store,
        initial,
        commits,
        trace,
        inputs: inputs.into_iter().collect(),
    })
}

/// The runtime catalog boundary: the recorded turns reach only the simulated
/// virtual clock and entropy stream and the deterministic scheduler, so no
/// recorded observation slot exists.
pub(super) fn boundary(
    trace: &molten_core::world_replay::PlaybackTransitionTrail,
) -> crate::failures::Result<molten_core::world_replay::PlaybackSightingEdge> {
    let adapter_cohort_ref =
        super::super::runtime::reference("aspen qualification runtime-spine replay adapter cohort");
    let protection_profile_ref =
        super::super::runtime::reference("aspen qualification runtime-spine replay protection profile");
    let inventory = crate::world_replay::runtime_playback_inventory(&crate::world_replay::RuntimeInventoryInput {
        profile_ref: trace.profile.profile_ref.as_str(),
        adapter_cohort_ref: &adapter_cohort_ref,
        protection_profile_ref: &protection_profile_ref,
        opaque_diagnostic_cohort_ref: None,
        scheduler_policy: molten_core::fabric_time::SchedulerReplayPolicy::Deterministic,
        sensitive_source_ids: &[],
    })?;
    let mut reached_sources = [
        crate::world_replay::CLOCK_VIRTUAL_TIME_SOURCE,
        crate::world_replay::ENTROPY_SEEDED_STREAM_SOURCE,
        crate::world_replay::SCHEDULER_DECISION_SOURCE,
    ]
    .map(ToString::to_string)
    .to_vec();
    reached_sources.sort();
    let mut ledger = molten_core::world_replay::PlaybackSightingLedger {
        schema: molten_core::world_replay::REPLAY_OBSERVATION_LEDGER_SCHEMA.to_string(),
        ledger_ref: String::new(),
        inventory_ref: inventory.inventory_ref.clone(),
        trace_ref: trace.trace_ref.clone(),
        reached_sources,
        slots: Vec::new(),
        observations: Vec::new(),
    };
    ledger.ledger_ref = molten_core::world_replay::identify_playback_sighting_ledger(&ledger)
        .map_err(|issue| super::super::invalid(format!("replay observation ledger identity: {issue:?}")))?;
    debug_assert!(!ledger.ledger_ref.is_empty());
    debug_assert_eq!(ledger.trace_ref, trace.trace_ref);
    Ok(molten_core::world_replay::PlaybackSightingEdge {
        inventory,
        ledger,
        opaque_diagnostics: Vec::new(),
    })
}

pub(super) fn inventory_bytes(
    inventory: &molten_core::world_replay::PlaybackSourceManifest,
) -> crate::failures::Result<Vec<u8>> {
    crate::codec::canonical_bytes(&crate::codec::record("aspen-replay-source-inventory-v1", vec![
        crate::codec::string(&inventory.schema),
        crate::codec::string(&inventory.inventory_ref),
        crate::codec::string(&inventory.profile_ref),
        crate::codec::string(&inventory.adapter_cohort_ref),
        crate::codec::string(&inventory.protection_profile_ref),
        crate::codec::sequence(inventory.opaque_diagnostic_cohort_ref.iter().map(crate::codec::string).collect()),
        crate::codec::sequence(
            inventory
                .sources
                .iter()
                .map(|source| {
                    crate::codec::record("source", vec![
                        crate::codec::string(&source.source_id),
                        crate::codec::string(source.kind.as_str()),
                        crate::codec::string(source.handling.as_str()),
                        crate::codec::bool_value(crate::codec::BooleanAtom::from(source.is_external_mutation)),
                        crate::codec::bool_value(crate::codec::BooleanAtom::from(source.is_sensitive)),
                    ])
                })
                .collect(),
        ),
    ]))
}

pub(super) fn ledger_bytes(
    ledger: &molten_core::world_replay::PlaybackSightingLedger,
) -> crate::failures::Result<Vec<u8>> {
    crate::codec::canonical_bytes(&crate::codec::record("aspen-replay-observation-ledger-v1", vec![
        crate::codec::string(&ledger.schema),
        crate::codec::string(&ledger.ledger_ref),
        crate::codec::string(&ledger.inventory_ref),
        crate::codec::string(&ledger.trace_ref),
        crate::codec::sequence(ledger.reached_sources.iter().map(crate::codec::string).collect()),
        crate::codec::sequence(
            ledger
                .slots
                .iter()
                .map(|slot| {
                    crate::codec::record("slot", vec![
                        crate::codec::u64_value(slot.step_position),
                        crate::codec::u64_value(slot.logical_position),
                        crate::codec::string(&slot.source_id),
                        crate::codec::string(&slot.operation_id),
                        crate::codec::string(&slot.request_ref),
                    ])
                })
                .collect(),
        ),
        crate::codec::sequence(
            ledger
                .observations
                .iter()
                .map(|observation| crate::codec::string(&observation.observation_ref))
                .collect(),
        ),
    ]))
}
