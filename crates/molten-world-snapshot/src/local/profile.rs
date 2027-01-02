#[path = "profile/cohort.rs"]
mod cohort;

use molten_core::world_snapshot::*;
use preserves::ValueImpl;

pub const LOCAL_LOGICAL_RUNTIME_PROFILE: &str = "runtime-spine-committed-turn-v1";
pub const MAX_LOCAL_LOGICAL_IMAGE_BYTES: u64 = 16 * 1_048_576;

pub struct LogicalRuntimeImage {
    pub snapshot: molten_engine_shell::RuntimeSnapshot,
    pub history: Vec<molten_preserves_core::model::PackedValue>,
    pub unresolved_effects: Vec<molten_engine_shell::RuntimeEvent>,
    pub policy_ref: String,
}

pub fn local_logical_profile_ref() -> molten_node_host::error::Result<String> {
    molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("logical-runtime-profile-v1", vec![
        molten_preserves_shell::string(LOCAL_LOGICAL_RUNTIME_PROFILE),
    ]))
}

/// Observe the executing process, not an operator-supplied descriptor.
pub fn observe_local_logical_cohort() -> molten_node_host::error::Result<CheckpointCohort> {
    // The executing image and declared ABI facts cannot change within this process.
    // Root configuration and current admission are deliberately not cached here.
    static COHORT: std::sync::Mutex<Option<CheckpointCohort>> = std::sync::Mutex::new(None);
    let mut cached = COHORT.lock().map_err(|_| invalid("runtime cohort measurement lock poisoned"))?;
    if let Some(cohort) = cached.as_ref() {
        return Ok(cohort.clone());
    }
    let cohort = cohort::measure_embedded_logical_group()?;
    *cached = Some(cohort.clone());
    Ok(cohort)
}

impl LogicalRuntimeImage {
    pub fn canonical_bytes(&self) -> molten_node_host::error::Result<Vec<u8>> {
        self.validate()?;
        let bytes = molten_preserves_core::writer::encode_canonical(&molten_preserves_core::build::record(
            "runtime-spine-image-v1",
            vec![
                self.snapshot.to_value(),
                molten_preserves_core::build::sequence(self.history.clone()),
                effects(&self.unresolved_effects),
                molten_preserves_core::build::string(&self.policy_ref),
            ],
        ));
        if bytes.len() as u64 > MAX_LOCAL_LOGICAL_IMAGE_BYTES {
            return Err(invalid("runtime image exceeds byte bound"));
        }
        Ok(bytes)
    }

    pub fn from_bytes(bytes: &[u8]) -> molten_node_host::error::Result<Self> {
        if bytes.len() as u64 > MAX_LOCAL_LOGICAL_IMAGE_BYTES {
            return Err(invalid("runtime image exceeds byte bound"));
        }
        let decoded = molten_preserves_shell::strict_canonical_decode(bytes)?;
        let f = molten_preserves_shell::simple_record_fields(&decoded.value, "runtime-spine-image-v1", 4)?;
        let snapshot_value = molten_preserves_shell::value_to_iovalue(&f[0]);
        let image = Self {
            snapshot: molten_engine_shell::RuntimeSnapshot::from_canonical_bytes(
                &molten_preserves_shell::canonical_bytes(&snapshot_value)?,
            )?,
            history: parse_values(&f[1])?
                .as_slice()
                .iter()
                .map(molten_preserves_shell::packed_from_iovalue)
                .collect::<molten_node_host::error::Result<Vec<_>>>()?,
            unresolved_effects: parse_values(&f[2])?
                .as_slice()
                .iter()
                .map(parse_effect)
                .collect::<molten_node_host::error::Result<Vec<_>>>()?,
            policy_ref: molten_preserves_shell::required_string_field(&f[3], "image policy")?,
        };
        if image.canonical_bytes()? != bytes {
            return Err(invalid("runtime image is not normalized"));
        }
        debug_assert!(bytes.len() as u64 <= MAX_LOCAL_LOGICAL_IMAGE_BYTES);
        debug_assert_eq!(f.len(), 4);
        Ok(image)
    }

    fn validate(&self) -> molten_node_host::error::Result<()> {
        self.snapshot.validate_for_restore()?;
        molten_preserves_shell::validate_content_ref(&self.policy_ref)?;
        if self.history.len() > 4096 || self.unresolved_effects.len() > 4096 {
            return Err(invalid("runtime image exceeds resume bounds"));
        }
        let mut previous = None;
        for event in &self.unresolved_effects {
            let molten_engine_shell::RuntimeEvent::EffectRequest { sequence, .. } = event else {
                return Err(invalid("unresolved runtime effect is not a request"));
            };
            parse_effect(&molten_preserves_shell::iovalue_from_packed(&event.to_value())?)?;
            if *sequence >= self.snapshot.effect_sequence || previous.is_some_and(|prior| prior >= *sequence) {
                return Err(invalid("unresolved effect sequence is crossed or non-normalized"));
            }
            previous = Some(*sequence);
        }
        Ok(())
    }

    pub(super) fn projections(
        &self,
        cohort: &CheckpointCohort,
    ) -> molten_node_host::error::Result<std::collections::BTreeMap<CheckpointComponentKind, Vec<u8>>> {
        let mut projections = std::collections::BTreeMap::new();
        for kind in LOGICAL_COMPONENTS {
            if projections.len() >= LOGICAL_COMPONENTS.len() {
                return Err(invalid("runtime component inventory exceeds profile bound"));
            }
            let value = match kind {
                CheckpointComponentKind::DurableState => {
                    projections.insert(*kind, self.canonical_bytes()?);
                    continue;
                }
                CheckpointComponentKind::Artifact => molten_preserves_core::build::sequence(
                    cohort
                        .facts
                        .iter()
                        .filter(|fact| fact.kind == CohortFactKind::RuntimeBuild)
                        .map(|fact| molten_preserves_core::build::string(&fact.identity))
                        .collect(),
                ),
                CheckpointComponentKind::Schema => {
                    molten_preserves_core::build::string("runtime-snapshot-v1/runtime-spine-image-v1")
                }
                CheckpointComponentKind::Tasks => molten_preserves_core::build::sequence(
                    self.snapshot.facets.values().map(|facet| facet.to_value()).collect(),
                ),
                CheckpointComponentKind::History => molten_preserves_core::build::sequence(self.history.clone()),
                CheckpointComponentKind::Effects => molten_preserves_core::build::record("effects", vec![
                    molten_preserves_core::build::u64_value(self.snapshot.effect_sequence),
                    effects(&self.unresolved_effects),
                ]),
                CheckpointComponentKind::Scheduler => molten_preserves_core::build::sequence(
                    self.snapshot.messages.iter().map(|message| message.to_value()).collect(),
                ),
                CheckpointComponentKind::Time => molten_preserves_core::build::u64_value(self.snapshot.logical_time),
                CheckpointComponentKind::Entropy => molten_preserves_core::build::u64_value(self.snapshot.rng_state),
                CheckpointComponentKind::RuntimeProfile => molten_preserves_core::build::record("profile", vec![
                    molten_preserves_core::build::string(local_logical_profile_ref()?),
                    molten_preserves_core::build::string(cohort.cohort_ref.as_str()),
                ]),
                CheckpointComponentKind::Policy => molten_preserves_core::build::string(&self.policy_ref),
                CheckpointComponentKind::MachineDescriptor
                | CheckpointComponentKind::CpuState
                | CheckpointComponentKind::Memory
                | CheckpointComponentKind::DeviceState
                | CheckpointComponentKind::DiskState
                | CheckpointComponentKind::BackendState => return Err(invalid("unsupported runtime image component")),
            };
            projections.insert(
                *kind,
                molten_preserves_core::writer::encode_canonical(&molten_preserves_core::build::record(
                    "runtime-spine-component-v1",
                    vec![molten_preserves_core::build::string(kind.as_str()), value],
                )),
            );
        }
        debug_assert_eq!(projections.len(), LOGICAL_COMPONENTS.len());
        debug_assert!(projections.contains_key(&CheckpointComponentKind::DurableState));
        Ok(projections)
    }
}

pub(super) fn image_descriptor(
    image: &LogicalRuntimeImage,
    cohort: CheckpointCohort,
    commit: molten_core::world_commit::WorldCommitRef,
) -> molten_node_host::error::Result<CheckpointDescriptor> {
    let components = image
        .projections(&cohort)?
        .into_iter()
        .map(|(kind, bytes)| {
            let identity = molten_preserves_shell::content_ref_from_bytes(&bytes);
            let root = kind
                .root_kind()
                .map(|root| molten_core::world_commit::RevisionRootRef::parse(root, identity.clone()))
                .transpose()
                .map_err(|error| invalid(format!("component root: {error:?}")))?;
            Ok(CheckpointComponent {
                kind,
                identity,
                root,
                owner: ComponentOwner::Molten,
            })
        })
        .collect::<molten_node_host::error::Result<Vec<_>>>()?;
    debug_assert_eq!(components.len(), LOGICAL_COMPONENTS.len());
    debug_assert!(!cohort.cohort_ref.as_str().is_empty());
    Ok(CheckpointDescriptor {
        class: CheckpointClass::Logical,
        commit_ref: commit,
        profile_ref: molten_core::world_commit::SnapshotProfileRef::new(local_logical_profile_ref()?)
            .map_err(|error| invalid(format!("profile: {error:?}")))?,
        cohort,
        components,
        contains_live_handle: false,
        synchronization: None,
    })
}

fn effects(events: &[molten_engine_shell::RuntimeEvent]) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::sequence(events.iter().map(|event| event.to_value()).collect())
}

fn parse_values(
    value: &preserves::Value<preserves::IOValue>,
) -> molten_node_host::error::Result<Vec<preserves::IOValue>> {
    let values = value.collect_sequence().ok_or_else(|| invalid("expected complete image entries"))?;
    if values.len() > 4096 {
        return Err(invalid("runtime image entry bound"));
    }
    Ok(values.as_slice().iter().map(molten_preserves_shell::value_to_iovalue).collect())
}

fn parse_effect(value: &preserves::IOValue) -> molten_node_host::error::Result<molten_engine_shell::RuntimeEvent> {
    let fields = value
        .collect_simple_record("runtime-event-effect-request-v1", None)
        .ok_or_else(|| invalid("expected complete unresolved runtime effect request"))?;
    let arity = fields.len();
    if arity != 3 && arity != 4 {
        return Err(invalid("unresolved effect request arity"));
    }
    let effect = match (molten_preserves_shell::required_string_field(&fields[0], "effect")?.as_str(), arity) {
        ("clock", 3) => molten_engine_shell::RuntimeEffect::Clock,
        ("random", 4) => molten_engine_shell::RuntimeEffect::Random,
        _ => return Err(invalid("unsupported unresolved effect profile")),
    };
    let number = |v: &preserves::Value<preserves::IOValue>| -> molten_node_host::error::Result<u64> {
        v.as_u64()
            .ok_or_else(|| invalid("expected effect sequence/upper u64"))?
            .map_err(|e| invalid(format!("effect number: {e}")))
    };
    debug_assert!(arity == 3 || arity == 4);
    debug_assert_eq!(fields.len(), arity);
    Ok(molten_engine_shell::RuntimeEvent::EffectRequest {
        effect,
        actor: molten_preserves_shell::required_string_field(&fields[1], "effect actor")?,
        sequence: number(&fields[2])?,
        upper: if arity == 4 { Some(number(&fields[3])?) } else { None },
    })
}

fn invalid(msg: impl Into<String>) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(msg)
}
