//! Current replay admission and the signed execution token it admits.

// pqc-interop-quarantine: world qualification harness exercising legacy v1 Ed25519 execution tokens

use ed25519_dalek::Signer;
use ed25519_dalek::Verifier;

use crate::world_replay::WorldReplayAdmissionPort;

const AUTHORITY_PATH: &str = "storage/world-replay/current-authority.preserves";
const AUTHORITY_RECORD: &str = "aspen-qualification-replay-authority-v1";
const TOKEN_KIND: &str = "world-replay-execution";
const REPLAY_ABILITY: &str = "world/replay/execute";
const REPLAY_SCOPE: &str = "runtime-spine-committed-turn-v1";
const MAX_REPLAY_TURNS: usize = 16;
const MAX_AUTHORITY_BYTES: u64 = 65_536;

/// Current replay admission, observed when the replay service asks for it:
/// authority from capability admission of an Ed25519-signed token against the
/// current revocation document, plus artifact, schema, resource, runtime and
/// effect facts of this process and this capsule.
pub(super) struct CurrentAuthority {
    pub(super) destination: super::ports::Shared,
    pub(super) issuer: ed25519_dalek::VerifyingKey,
    pub(super) token: crate::capabilities_core::GrantToken,
    pub(super) signature: ed25519_dalek::Signature,
    pub(super) boundary: molten_core::world_replay::PlaybackSightingEdge,
    pub(super) receipts: Vec<preserves::IOValue>,
}

impl CurrentAuthority {
    fn revocations(root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<(u64, Vec<String>)> {
        use preserves::ValueImpl as _;
        let bytes = root.read(&crate::node_state::RelativePath::parse(AUTHORITY_PATH)?, MAX_AUTHORITY_BYTES)?;
        let value = crate::codec::parse_canonical_bytes(&bytes)?;
        let fields = crate::codec::simple_record_fields(&value, AUTHORITY_RECORD, 2)?;
        let generation = fields[0]
            .as_u64()
            .ok_or_else(|| super::super::invalid("current authority generation missing"))?
            .map_err(|error| super::super::invalid(format!("current authority generation: {error}")))?;
        let revoked = fields[1]
            .collect_sequence()
            .ok_or_else(|| super::super::invalid("current revocations must be a sequence"))?
            .as_slice()
            .iter()
            .map(|reference| crate::codec::required_string_field(reference, "revocation ref"))
            .collect::<crate::failures::Result<Vec<_>>>()?;
        Ok((generation, revoked))
    }

    pub(super) fn publish(
        root: &crate::node_state::DirectoryRoot,
        generation: u64,
        revoked: &[String],
    ) -> crate::failures::Result<()> {
        let bytes = crate::codec::canonical_bytes(&crate::codec::record(AUTHORITY_RECORD, vec![
            crate::codec::u64_value(generation),
            crate::codec::sequence(revoked.iter().map(crate::codec::string).collect()),
        ]))?;
        root.create_dir_all(&crate::node_state::RelativePath::parse("storage/world-replay")?)?;
        root.write(&crate::node_state::RelativePath::parse(AUTHORITY_PATH)?, &bytes)
    }

    fn signature_verified(&self) -> crate::failures::Result<bool> {
        let bytes = crate::codec::canonical_bytes(&crate::capabilities_core::capability_token_value(&self.token)?)?;
        Ok(self.token.issuer_ref == super::super::runtime::key_ref(&self.issuer)
            && self.issuer.verify(&bytes, &self.signature).is_ok())
    }
}

impl WorldReplayAdmissionPort for CurrentAuthority {
    fn observe_current(
        &mut self,
        trace: &molten_core::world_replay::PlaybackTransitionTrail,
        capsule: &molten_core::world_replay::PlaybackPod,
    ) -> crate::failures::Result<crate::world_replay::PlaybackAdmissionObservation> {
        let destination = self.destination.borrow();
        let (generation, revoked) = Self::revocations(&destination.node.root)?;
        let proofset = crate::capabilities_core::GrantProofset {
            holder_ref: self.token.holder_ref.clone(),
            session_ref: self.token.session_ref.clone(),
            context_ref: self.token.context_ref.clone(),
            tokens: vec![self.token.clone()],
            policy_refs: vec![super::super::runtime::policy_ref()],
            resource_refs: Vec::new(),
            revocation_refs: revoked,
            evidence_refs: Vec::new(),
        };
        let request = crate::capabilities_core::GrantRequest {
            holder_ref: self.token.holder_ref.clone(),
            session_ref: self.token.session_ref.clone(),
            context_ref: capsule.capsule_ref.clone(),
            resource_ref: trace.trace_ref.clone(),
            ability: REPLAY_ABILITY.to_string(),
            scope: REPLAY_SCOPE.to_string(),
            at_tick: generation,
            required_policy_refs: vec![super::super::runtime::policy_ref()],
            required_resource_refs: Vec::new(),
            required_token_kind: Some(TOKEN_KIND.to_string()),
            caveat_context: Vec::new(),
        };
        let admission = crate::capabilities_core::admit_capability(&proofset, &request)?;
        let is_authority_admitted = admission.decision == "pass" && self.signature_verified()?;
        let observed_cohort = destination.node.adapter()?.observed_cohort().cohort_ref.clone();
        let is_artifact_admitted = observed_cohort == destination.descriptor.cohort.cohort_ref;
        let is_schema_admitted =
            trace.steps.iter().all(|step| step.input.schema_ref == super::history::step_schema_ref());
        let is_resource_admitted = trace.steps.len() <= MAX_REPLAY_TURNS;
        let is_runtime_admitted = trace.profile.profile_ref.as_str()
            == crate::world_snapshot::local_logical_profile_ref()?
            && trace.profile.cohort_ref.is_none();
        let is_effect_admitted = self.boundary.ledger.reached_sources.iter().all(|source_id: &String| {
            self.boundary.inventory.source(source_id).is_some_and(|source| !source.is_external_mutation)
        });
        let facts = [
            is_authority_admitted,
            is_artifact_admitted,
            is_schema_admitted,
            is_resource_admitted,
            is_runtime_admitted,
            is_effect_admitted,
        ];
        let observation_ref = observation_digest(trace, capsule, &admission.receipt_ref, generation, &facts)?;
        self.receipts.push(admission.value);
        debug_assert!(!observation_ref.is_empty());
        debug_assert!(!self.receipts.is_empty());
        Ok(crate::world_replay::PlaybackAdmissionObservation {
            observation_ref,
            trace_ref: trace.trace_ref.clone(),
            capsule_ref: capsule.capsule_ref.clone(),
            profile_ref: trace.profile.profile_ref.as_str().to_string(),
            generation,
            authority_admitted: is_authority_admitted,
            artifact_admitted: is_artifact_admitted,
            schema_admitted: is_schema_admitted,
            resource_admitted: is_resource_admitted,
            runtime_admitted: is_runtime_admitted,
            effect_admitted: is_effect_admitted,
        })
    }
}

fn observation_digest(
    trace: &molten_core::world_replay::PlaybackTransitionTrail,
    capsule: &molten_core::world_replay::PlaybackPod,
    receipt_ref: &str,
    generation: u64,
    facts: &[bool; 6],
) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("aspen-qualification-replay-admission-v1", vec![
        crate::codec::string(&trace.trace_ref),
        crate::codec::string(&capsule.capsule_ref),
        crate::codec::string(receipt_ref),
        crate::codec::u64_value(generation),
        crate::codec::sequence(
            facts.iter().map(|held| crate::codec::bool_value(crate::codec::BooleanAtom::from(*held))).collect(),
        ),
    ]))
}

/// Sign the execution token and publish the current authority document; with
/// `revoke` the document revokes the token issuer.
pub(super) fn published_authority(
    root: &crate::node_state::DirectoryRoot,
    request: &molten_core::world_replay::PlaybackBlueprintRequest,
    revoke: bool,
    generation: u64,
) -> crate::failures::Result<(
    ed25519_dalek::VerifyingKey,
    crate::capabilities_core::GrantToken,
    ed25519_dalek::Signature,
)> {
    let issuer = super::super::runtime::fixture_key("world replay execution authority");
    let (token, signature) = execution_token(&issuer, request)?;
    let revoked = if revoke {
        vec![token.issuer_ref.clone()]
    } else {
        Vec::new()
    };
    CurrentAuthority::publish(root, generation, &revoked)?;
    Ok((issuer.verifying_key(), token, signature))
}

/// Sign the replay execution token the current authority admits.
pub(super) fn execution_token(
    issuer: &ed25519_dalek::SigningKey,
    request: &molten_core::world_replay::PlaybackBlueprintRequest,
) -> crate::failures::Result<(crate::capabilities_core::GrantToken, ed25519_dalek::Signature)> {
    let token = crate::capabilities_core::GrantToken {
        token_kind: TOKEN_KIND.to_string(),
        issuer_ref: super::super::runtime::key_ref(&issuer.verifying_key()),
        holder_ref: super::super::runtime::reference("aspen qualification replay executor"),
        session_ref: super::super::runtime::reference("aspen qualification replay session"),
        context_ref: request.capsule.capsule_ref.clone(),
        resource_ref: request.trace.trace_ref.clone(),
        ability: REPLAY_ABILITY.to_string(),
        scope: REPLAY_SCOPE.to_string(),
        attenuation: "exact".to_string(),
        caveats: Vec::new(),
        expires_at_tick: super::AUTHORITY_GENERATION,
        revoked_refs: Vec::new(),
        policy_refs: vec![super::super::runtime::policy_ref()],
        resource_refs: Vec::new(),
        delegation_refs: Vec::new(),
        evidence_refs: Vec::new(),
    };
    let bytes = crate::codec::canonical_bytes(&crate::capabilities_core::capability_token_value(&token)?)?;
    let signature = issuer.sign(&bytes);
    debug_assert!(!bytes.is_empty());
    debug_assert!(!token.issuer_ref.is_empty());
    Ok((token, signature))
}
