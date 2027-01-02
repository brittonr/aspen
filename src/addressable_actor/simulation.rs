use molten_core::addressable_actor::*;

use super::*;

const SIMULATION_ENGINE_EPOCH: u64 = 1;

#[derive(Clone, Debug)]
pub struct Step {
    pub operation_id: String,
    pub logical_tick: u64,
    pub operation: EntityOperation,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub receipt_refs: Vec<String>,
    pub final_state: PublishedState,
    pub effect_observations: Vec<EffectObservation>,
    pub status_refs: Vec<String>,
    pub deterministic: bool,
    pub authorizes_production: bool,
}

pub struct SequenceRunInput<'a> {
    pub profile: &'a EntitySpec,
    pub actor_key: &'a EntityKey,
    pub system_extension_manifest_ref: &'a str,
    pub placement_ref: &'a str,
    pub steps: &'a [Step],
    pub scripted_effects: &'a [EffectDisposition],
}

// r[impl molten.addressable_actor.verification]
pub fn simulate_sequence(input: SequenceRunInput<'_>) -> Result<Report> {
    let SequenceRunInput {
        profile,
        actor_key,
        system_extension_manifest_ref,
        placement_ref,
        steps,
        scripted_effects,
    } = input;
    let initial = EntityLedger::dormant(
        identify_entity_key(actor_key),
        identify_entity_profile(profile),
        system_extension_manifest_ref.to_string(),
        placement_ref.to_string(),
        ADDRESSABLE_ACTOR_INITIAL_GENERATION,
    );
    let mut commit = CommitPort::default();
    let mut effects = EffectPort {
        scripted: scripted_effects.iter().copied().collect(),
    };
    let mut statuses = StatusPort::default();
    let mut receipt_refs = Vec::with_capacity(steps.len());
    // Each step consumes scripted outcomes plus at most one unscripted denial or failure.
    let mut effect_observations = Vec::with_capacity(steps.len().saturating_add(scripted_effects.len()));

    for step in steps {
        let current = commit.state.as_ref().map_or_else(|| initial.clone(), |published| published.state.clone());
        let expected = expected_state(commit.state.as_ref());
        let request = simulated_request(&current, step);
        let host_binding = simulated_host_binding(&current, profile);
        let outcome = apply_request(&mut commit, &mut effects, &mut statuses, &Request {
            profile,
            actor_key,
            host_binding: &host_binding,
            expected,
            request: &request,
            requested_engine_epoch: SIMULATION_ENGINE_EPOCH,
        })?;
        receipt_refs.push(outcome.receipt.receipt_ref);
        effect_observations.extend(outcome.effect_observations);
    }
    if !effects.scripted.is_empty() {
        return Err(Error::Port(PortError::new(
            "actor-simulation-script",
            "unused scripted effect outcomes remain",
            OutcomeCertainty::Known,
        )));
    }
    let final_state = commit.state.ok_or_else(|| {
        Error::Port(PortError::new(
            "actor-simulation-state",
            "simulation produced no committed actor state",
            OutcomeCertainty::Known,
        ))
    })?;
    debug_assert_eq!(receipt_refs.len(), steps.len());
    debug_assert!(effects.scripted.is_empty());
    Ok(Report {
        receipt_refs,
        final_state,
        effect_observations,
        status_refs: statuses.refs,
        deterministic: true,
        authorizes_production: false,
    })
}

fn expected_state(published: Option<&PublishedState>) -> ExpectedState {
    published.map_or(
        ExpectedState {
            state_ref: None,
            revision: ADDRESSABLE_ACTOR_INITIAL_REVISION,
        },
        |published| ExpectedState {
            state_ref: Some(published.state_ref.clone()),
            revision: published.revision,
        },
    )
}

/// The step's request against the current actor state, with every admission fact current.
fn simulated_request(current: &EntityLedger, step: &Step) -> EntityCall {
    let admission = EntityAdmissionFacts {
        profile_ref: current.profile_ref.clone(),
        system_extension_manifest_ref: current.system_extension_manifest_ref.clone(),
        authority_ref: r#ref("authority"),
        resource_ref: r#ref("resource"),
        adapter_ref: r#ref("adapter"),
        policy_current: true,
        capability_current: true,
        placement_current: true,
        generation_current: true,
        resources_admitted: true,
        adapter_admitted: true,
    };
    debug_assert!(!current.actor_key_ref.is_empty());
    debug_assert!(!step.operation_id.is_empty());
    EntityCall {
        schema: ACTOR_REQUEST_SCHEMA.to_string(),
        operation_id: step.operation_id.clone(),
        actor_key_ref: current.actor_key_ref.clone(),
        placement_ref: current.placement_ref.clone(),
        extension_generation: current.extension_generation,
        expected_lifecycle_sequence: current.lifecycle_sequence,
        logical_tick: step.logical_tick,
        admission,
        operation: step.operation.clone(),
    }
}

/// Host binding facts for the current actor state under the profile's delivery profile, all
/// admitted.
fn simulated_host_binding(current: &EntityLedger, profile: &EntitySpec) -> HostBindingFacts {
    HostBindingFacts {
        schema: ACTOR_HOST_BINDING_SCHEMA.to_string(),
        actor_key_ref: current.actor_key_ref.clone(),
        profile_ref: current.profile_ref.clone(),
        system_extension_manifest_ref: current.system_extension_manifest_ref.clone(),
        placement_ref: current.placement_ref.clone(),
        extension_generation: current.extension_generation,
        system_extension_generation: current.extension_generation,
        system_extension_phase: extension_phase(current.phase),
        system_extension_checkpoint_ref: current.checkpoint_ref.clone(),
        delivery_profile_ref: profile.delivery_profile_ref.clone(),
        policy_current: true,
        capability_current: true,
        placement_current: true,
        resources_admitted: true,
        adapter_admitted: true,
    }
}

#[derive(Default)]
struct CommitPort {
    state: Option<PublishedState>,
}

impl ActorCommitPort for CommitPort {
    fn load(&self, actor_key_ref: &str) -> PortResult<Option<PublishedState>> {
        if self.state.as_ref().is_some_and(|published| published.state.actor_key_ref != actor_key_ref) {
            return Err(PortError::new(
                "actor-simulation-key",
                "simulation actor key crossed state",
                OutcomeCertainty::Known,
            ));
        }
        Ok(self.state.clone())
    }

    fn compare_and_commit(&mut self, request: &CommitRequest) -> PortResult<CommitObservation> {
        if !expected_matches(&request.expected, self.state.as_ref()) {
            return Ok(CommitObservation {
                disposition: CommitDisposition::Stale,
                currentness: CommitCurrentness::Linearizable,
                durability: DurabilityOutcome::Durable,
                engine_epoch: SIMULATION_ENGINE_EPOCH,
                observed_state_ref: self.state.as_ref().map(|published| published.state_ref.clone()),
            });
        }
        if self.state.as_ref() == Some(&request.next) {
            return Ok(CommitObservation {
                disposition: CommitDisposition::AlreadyApplied,
                currentness: CommitCurrentness::Linearizable,
                durability: DurabilityOutcome::Durable,
                engine_epoch: SIMULATION_ENGINE_EPOCH,
                observed_state_ref: Some(request.next.state_ref.clone()),
            });
        }
        self.state = Some(request.next.clone());
        debug_assert!(self.state.is_some());
        debug_assert!(!request.next.state_ref.is_empty());
        Ok(CommitObservation {
            disposition: CommitDisposition::Applied,
            currentness: CommitCurrentness::Linearizable,
            durability: DurabilityOutcome::Durable,
            engine_epoch: SIMULATION_ENGINE_EPOCH,
            observed_state_ref: Some(request.next.state_ref.clone()),
        })
    }
}

struct EffectPort {
    scripted: std::collections::VecDeque<EffectDisposition>,
}

impl ActorEffectPort for EffectPort {
    fn observe_admission(&mut self, effect: &EntityEffectIntent) -> PortResult<EffectAdmissionObservation> {
        Ok(EffectAdmissionObservation {
            admission_ref: r#ref(&effect.effect_ref),
            actor_key_ref: effect.actor_key_ref.clone(),
            profile_ref: effect.profile_ref.clone(),
            system_extension_manifest_ref: effect.system_extension_manifest_ref.clone(),
            placement_ref: effect.placement_ref.clone(),
            extension_generation: effect.extension_generation,
            policy_current: true,
            capability_current: true,
            placement_current: true,
            generation_current: true,
            resources_admitted: true,
            adapter_admitted: true,
        })
    }

    fn execute(
        &mut self,
        effect: &EntityEffectIntent,
        admission: &EffectAdmissionObservation,
    ) -> PortResult<EffectObservation> {
        let disposition = self.scripted.pop_front().ok_or_else(|| {
            PortError::new("actor-simulation-script", "scripted effect outcome is missing", OutcomeCertainty::Known)
        })?;
        Ok(EffectObservation {
            effect_ref: effect.effect_ref.clone(),
            admission_ref: admission.admission_ref.clone(),
            disposition,
            outcome_ref: matches!(disposition, EffectDisposition::Succeeded)
                .then(|| r#ref(&format!("outcome:{}", effect.effect_ref))),
        })
    }
}

#[derive(Default)]
struct StatusPort {
    refs: Vec<String>,
}

impl ActorStatusPort for StatusPort {
    fn publish_status(&mut self, status: &EntitySummary) -> PortResult<StatusObservation> {
        let status_ref = identify_canonical_status(status)
            .map_err(|error| PortError::new("actor-simulation-status", error.to_string(), OutcomeCertainty::Known))?;
        self.refs.push(status_ref.clone());
        Ok(StatusObservation {
            status_ref: Some(status_ref),
            outcome_unknown: false,
        })
    }
}

fn extension_phase(phase: EntityPhase) -> molten_core::system_extension::LifecyclePhase {
    match phase {
        EntityPhase::Dormant => molten_core::system_extension::LifecyclePhase::Drained,
        EntityPhase::Starting => molten_core::system_extension::LifecyclePhase::Starting,
        EntityPhase::Running => molten_core::system_extension::LifecyclePhase::Running,
        EntityPhase::Draining => molten_core::system_extension::LifecyclePhase::Draining,
        EntityPhase::Stopped => molten_core::system_extension::LifecyclePhase::Stopped,
        EntityPhase::Degraded => molten_core::system_extension::LifecyclePhase::Failed,
        EntityPhase::Recovering => molten_core::system_extension::LifecyclePhase::Recovering,
    }
}

fn expected_matches(expected: &ExpectedState, observed: Option<&PublishedState>) -> bool {
    match (&expected.state_ref, observed) {
        (None, None) => expected.revision == ADDRESSABLE_ACTOR_INITIAL_REVISION,
        (Some(expected_ref), Some(observed)) => {
            expected.revision == observed.revision && expected_ref == &observed.state_ref
        }
        _ => false,
    }
}

fn r#ref(label: &str) -> String {
    let mut hasher = blake3::Hasher::new_derive_key("onixresearch.molten.addressable-actor-simulation-reference.v1");
    hasher.update(label.as_bytes());
    format!("blake3:{}", hasher.finalize().to_hex())
}
