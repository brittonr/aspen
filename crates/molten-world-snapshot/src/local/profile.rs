use std::io::Read;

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
pub fn observe_local_logical_cohort() -> molten_node_host::error::Result<SnapshotCohort> {
    // The executing image and declared ABI facts cannot change within this process.
    // Root configuration and current admission are deliberately not cached here.
    static COHORT: std::sync::Mutex<Option<SnapshotCohort>> = std::sync::Mutex::new(None);
    let mut cached = COHORT.lock().map_err(|_| invalid("runtime cohort measurement lock poisoned"))?;
    if let Some(cohort) = cached.as_ref() {
        return Ok(cohort.clone());
    }
    let cohort = measure_local_logical_cohort()?;
    *cached = Some(cohort.clone());
    Ok(cohort)
}

fn measure_local_logical_cohort() -> molten_node_host::error::Result<SnapshotCohort> {
    let mut executable = std::fs::File::open("/proc/self/exe").map_err(molten_node_host::error::Failure::from)?;
    if executable.metadata().map_err(molten_node_host::error::Failure::from)?.len() > 2_147_483_648 {
        return Err(invalid("runtime executable exceeds measurement bound"));
    }
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0_u8; 65_536];
    let mut measured = 0_u64;
    loop {
        let count = executable.read(&mut buffer).map_err(molten_node_host::error::Failure::from)?;
        if count == 0 {
            break;
        }
        measured = measured
            .checked_add(count as u64)
            .ok_or_else(|| invalid("runtime executable measurement overflow"))?;
        if measured > 2_147_483_648 {
            return Err(invalid("runtime executable grew beyond measurement bound"));
        }
        hasher.update(&buffer[..count]);
    }
    let build = format!("blake3:{}", hasher.finalize().to_hex());
    let mut facts = Vec::with_capacity(LOGICAL_COHORT_FACTS.len());
    for kind in LOGICAL_COHORT_FACTS {
        let meaning = match kind {
            CohortFactKind::RuntimeBuild => build.as_str(),
            CohortFactKind::RuntimeAbi => "runtime-snapshot-v1",
            CohortFactKind::SchemaSet => "runtime-spine-image-v1/closed-component-projections-v1",
            CohortFactKind::HandlerSet => "molten-runtime-state/committed-turn",
            CohortFactKind::TaskModel => "runtime-facets/committed-no-inflight-turn",
            CohortFactKind::SchedulerProfile => "runtime-state/ordered-pending-message-set",
            CohortFactKind::TimeProfile => "runtime-state/logical-u64",
            CohortFactKind::EntropyProfile => "runtime-state/xorshift64-star/noncryptographic",
            CohortFactKind::EffectProfile => "runtime-state/effect-sequence/unresolved-no-dispatch",
            _ => return Err(invalid("unsupported local runtime cohort fact")),
        };
        let identity =
            molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("runtime-cohort-fact-v1", vec![
                molten_preserves_shell::string(kind.as_str()),
                molten_preserves_shell::string(meaning),
            ]))?;
        facts.push(CohortFact { kind: *kind, identity });
    }
    let cohort_ref =
        molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("runtime-cohort-v1", vec![
            molten_preserves_shell::sequence(
                facts
                    .iter()
                    .map(|f| {
                        molten_preserves_shell::record("fact", vec![
                            molten_preserves_shell::string(f.kind.as_str()),
                            molten_preserves_shell::string(&f.identity),
                        ])
                    })
                    .collect(),
            ),
        ]))?;
    let cohort_ref =
        molten_core::world_commit::SnapshotCohortRef::new(cohort_ref).map_err(|e| invalid(format!("cohort: {e:?}")))?;
    Ok(SnapshotCohort { cohort_ref, facts })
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
        cohort: &SnapshotCohort,
    ) -> molten_node_host::error::Result<std::collections::BTreeMap<SnapshotComponentKind, Vec<u8>>> {
        let mut projections = std::collections::BTreeMap::new();
        for kind in LOGICAL_COMPONENTS {
            if projections.len() >= LOGICAL_COMPONENTS.len() {
                return Err(invalid("runtime component inventory exceeds profile bound"));
            }
            let value = match kind {
                SnapshotComponentKind::DurableState => {
                    projections.insert(*kind, self.canonical_bytes()?);
                    continue;
                }
                SnapshotComponentKind::Artifact => molten_preserves_core::build::sequence(
                    cohort
                        .facts
                        .iter()
                        .filter(|fact| fact.kind == CohortFactKind::RuntimeBuild)
                        .map(|fact| molten_preserves_core::build::string(&fact.identity))
                        .collect(),
                ),
                SnapshotComponentKind::Schema => {
                    molten_preserves_core::build::string("runtime-snapshot-v1/runtime-spine-image-v1")
                }
                SnapshotComponentKind::Tasks => molten_preserves_core::build::sequence(
                    self.snapshot.facets.values().map(|facet| facet.to_value()).collect(),
                ),
                SnapshotComponentKind::History => molten_preserves_core::build::sequence(self.history.clone()),
                SnapshotComponentKind::Effects => molten_preserves_core::build::record("effects", vec![
                    molten_preserves_core::build::u64_value(self.snapshot.effect_sequence),
                    effects(&self.unresolved_effects),
                ]),
                SnapshotComponentKind::Scheduler => molten_preserves_core::build::sequence(
                    self.snapshot.messages.iter().map(|message| message.to_value()).collect(),
                ),
                SnapshotComponentKind::Time => molten_preserves_core::build::u64_value(self.snapshot.logical_time),
                SnapshotComponentKind::Entropy => molten_preserves_core::build::u64_value(self.snapshot.rng_state),
                SnapshotComponentKind::RuntimeProfile => molten_preserves_core::build::record("profile", vec![
                    molten_preserves_core::build::string(local_logical_profile_ref()?),
                    molten_preserves_core::build::string(cohort.cohort_ref.as_str()),
                ]),
                SnapshotComponentKind::Policy => molten_preserves_core::build::string(&self.policy_ref),
                _ => return Err(invalid("unsupported runtime image component")),
            };
            projections.insert(
                *kind,
                molten_preserves_core::writer::encode_canonical(&molten_preserves_core::build::record(
                    "runtime-spine-component-v1",
                    vec![molten_preserves_core::build::string(kind.as_str()), value],
                )),
            );
        }
        Ok(projections)
    }
}

pub(super) fn image_descriptor(
    image: &LogicalRuntimeImage,
    cohort: SnapshotCohort,
    commit: molten_core::world_commit::WorldCommitRef,
) -> molten_node_host::error::Result<SnapshotDescriptor> {
    let components = image
        .projections(&cohort)?
        .into_iter()
        .map(|(kind, bytes)| {
            let identity = molten_preserves_shell::content_ref_from_bytes(&bytes);
            let root = kind
                .root_kind()
                .map(|root| molten_core::world_commit::WorldRootRef::parse(root, identity.clone()))
                .transpose()
                .map_err(|error| invalid(format!("component root: {error:?}")))?;
            Ok(SnapshotComponent {
                kind,
                identity,
                root,
                owner: ComponentOwner::Molten,
            })
        })
        .collect::<molten_node_host::error::Result<Vec<_>>>()?;
    Ok(SnapshotDescriptor {
        class: SnapshotClass::Logical,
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
