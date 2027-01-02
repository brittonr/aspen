#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Gate {
    Schema,
    Policy,
    Capability,
    Provenance,
    Resource,
    Retention,
    Import,
}
const GATES: [Gate; 7] = [
    Gate::Schema,
    Gate::Policy,
    Gate::Capability,
    Gate::Provenance,
    Gate::Resource,
    Gate::Retention,
    Gate::Import,
];

pub struct LocalSubject<'a> {
    pub session_ref: &'a str,
    pub generation: u64,
    pub now: u64,
    pub head_ref: &'a str,
    pub artifact: &'a preserves::IOValue,
}

pub struct LocalGateObservation {
    pub gate: Gate,
    pub session_ref: String,
    pub generation: u64,
    pub head_ref: String,
    pub admitted: bool,
    pub evidence_ref: String,
}

/// Implemented by the owning local artifact/application extension, never the peer.
pub trait LocalImportAdmissionPort {
    fn admit(&mut self, gate: Gate, subject: &LocalSubject<'_>) -> crate::failures::Result<LocalGateObservation>;
}

pub struct Input<'a> {
    pub session: &'a molten_core::federation::Session,
    pub bounds: &'a molten_core::federation::PullBounds,
    pub generation: u64,
    pub now: u64,
    pub head_ref: &'a str,
    pub manifest_ref: &'a str,
    pub dag: &'a crate::dag_sync::GraphTransferOutcome,
}

pub struct Ports<'a> {
    pub admission: &'a mut dyn LocalImportAdmissionPort,
    pub quarantine: &'a crate::blocks::CapabilityChunkRoot,
    pub registry: &'a crate::journal::CapabilityLedgerRoot,
    pub durable: &'a crate::node_state::Scope,
}

pub struct Outcome {
    pub session: molten_core::federation::Session,
    pub receipt_ref: String,
    pub receipt: preserves::IOValue,
}

/// Checks receiver-plan correlation and reads the quarantined artifact matching the planned head.
fn verified_artifact(
    input: &Input<'_>,
    quarantine: &crate::blocks::CapabilityChunkRoot,
) -> crate::failures::Result<preserves::IOValue> {
    let is_plan_mismatch = input.dag.receipt.decision != molten_core::dag_sync::GraphPullDecision::Complete
        || input.dag.plan.generation != input.generation
        || input.dag.plan.epoch_ref.as_str() != input.session.session_ref;
    let is_head_unplanned = !input.dag.progress.verified.iter().any(|object| object.as_str() == input.head_ref)
        || !input.session.plan.missing.iter().any(|entry| entry.head_ref == input.head_ref);
    if is_plan_mismatch || is_head_unplanned {
        return Err(invalid("federation import requires a complete correlated receiver DAG plan"));
    }
    let selected = input
        .session
        .plan
        .missing
        .iter()
        .find(|entry| entry.head_ref == input.head_ref)
        .ok_or_else(|| invalid("unplanned local import"))?;
    let manifest = crate::blocks::read_manifest_with_root(quarantine, input.manifest_ref)?;
    if manifest.total_len != selected.bytes || manifest.total_len > input.bounds.fetch_bytes {
        return Err(invalid("quarantined object exceeds receiver-declared import byte budget"));
    }
    let read = crate::blocks::read_object_with_root(quarantine, input.manifest_ref)?;
    let artifact = crate::codec::parse_canonical_bytes(&read.bytes)?;
    if crate::codec::canonical_hash(&artifact)? != input.head_ref {
        return Err(invalid("federation import identity differs from receiver plan"));
    }
    debug_assert_eq!(manifest.total_len, selected.bytes);
    debug_assert!(manifest.total_len <= input.bounds.fetch_bytes);
    Ok(artifact)
}

// r[impl molten.federated_pull_runtime.receiver_pull]
pub fn commit_verified(input: &Input<'_>, ports: Ports<'_>) -> crate::failures::Result<Outcome> {
    let artifact = verified_artifact(input, ports.quarantine)?;
    let clock = molten_core::federation::SessionClock {
        generation: input.generation,
        now: input.now,
    };
    let verified = molten_core::federation::advance_session(
        input.session,
        &molten_core::federation::SessionEvent::Verified {
            head_ref: input.head_ref.to_string(),
            evidence_ref: input.dag.canonical_receipt.record_ref.clone(),
        },
        clock,
        input.bounds,
    )
    .map_err(session_error)?;
    let subject = LocalSubject {
        session_ref: &verified.session_ref,
        generation: input.generation,
        now: input.now,
        head_ref: input.head_ref,
        artifact: &artifact,
    };
    let prerequisites = run_gates(ports.admission, &subject)?;
    let admitted = molten_core::federation::advance_session(
        &verified,
        &molten_core::federation::SessionEvent::Admitted {
            head_ref: input.head_ref.to_string(),
            prerequisites,
        },
        clock,
        input.bounds,
    )
    .map_err(session_error)?;
    let receipt = phase_record("federation-import-complete-v1", input, &admitted.evidence_refs);
    let receipt_ref = crate::codec::canonical_hash(&receipt)?;
    let session = molten_core::federation::advance_session(
        &admitted,
        &molten_core::federation::SessionEvent::Committed {
            head_ref: input.head_ref.to_string(),
            evidence_ref: receipt_ref.clone(),
        },
        clock,
        input.bounds,
    )
    .map_err(session_error)?;
    let intent = phase_record("federation-import-intent-v1", input, &admitted.evidence_refs);
    persist(ports.durable, input.head_ref, PhaseTag("intent"), &intent)?;
    crate::journal::import_artifact_with_root(ports.registry, &artifact).map_err(|error| {
        invalid(&format!("federation import effect failed after durable intent; outcome requires readback: {error}"))
    })?;
    persist(ports.durable, input.head_ref, PhaseTag("complete"), &receipt).map_err(|error| {
        invalid(&format!("federation import committed but completion persistence is uncertain: {error}"))
    })?;
    debug_assert_eq!(session.generation, input.generation);
    debug_assert!(!receipt_ref.is_empty());
    Ok(Outcome {
        session,
        receipt_ref,
        receipt,
    })
}

fn run_gates(
    port: &mut dyn LocalImportAdmissionPort,
    subject: &LocalSubject<'_>,
) -> crate::failures::Result<molten_core::federation::ImportPrerequisites> {
    let mut refs = Vec::with_capacity(GATES.len());
    for gate in GATES {
        let observation = port.admit(gate, subject)?;
        let is_gate_denied = !observation.admitted || observation.gate != gate;
        let is_context_drifted = observation.session_ref != subject.session_ref
            || observation.generation != subject.generation
            || observation.head_ref != subject.head_ref;
        if is_gate_denied || is_context_drifted {
            return Err(invalid("local federation admission gate denied or context drifted"));
        }
        crate::codec::validate_content_ref(&observation.evidence_ref)?;
        refs.push(observation.evidence_ref);
    }
    debug_assert_eq!(refs.len(), GATES.len());
    debug_assert!(!subject.head_ref.is_empty());
    Ok(molten_core::federation::ImportPrerequisites {
        schema_ref: refs[0].clone(),
        policy_ref: refs[1].clone(),
        capability_ref: refs[2].clone(),
        provenance_ref: refs[3].clone(),
        resource_ref: refs[4].clone(),
        retention_ref: refs[5].clone(),
        import_ref: refs[6].clone(),
    })
}

fn phase_record(label: &'static str, input: &Input<'_>, evidence: &[String]) -> preserves::IOValue {
    crate::codec::record(label, vec![
        crate::codec::string(&input.session.session_ref),
        crate::codec::u64_value(input.generation),
        crate::codec::string(input.head_ref),
        crate::codec::string(&input.dag.canonical_receipt.record_ref),
        crate::codec::sequence(evidence.iter().map(crate::codec::string).collect()),
    ])
}
struct PhaseTag<'a>(&'a str);
fn persist(
    scope: &crate::node_state::Scope,
    head: &str,
    phase: PhaseTag<'_>,
    value: &preserves::IOValue,
) -> crate::failures::Result<()> {
    crate::codec::validate_content_ref(head)?;
    let path = crate::node_state::RelativePath::parse(&format!("federation-{}-{}.preserves", &head[7..], phase.0))?;
    scope.write(&path, &crate::codec::canonical_bytes(value)?)
}
fn session_error(issue: molten_core::federation::SessionIssue) -> crate::failures::Failure {
    invalid(&format!("federation session transition denied: {issue:?}"))
}
fn invalid(message: &str) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(message)
}
