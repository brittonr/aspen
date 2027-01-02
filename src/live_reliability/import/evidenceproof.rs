//! Pure verification of independently admitted public readiness observations; signatures grant no
//! authority.

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExpectedReadiness {
    pub probe_public_key: String,
    pub challenge: crate::live_reliability::authority::Challenge,
    pub state: crate::live_reliability::authority::ProbeState,
    /// The importer's independently held production-admission source for the environment it
    /// imports into. Without it, only the bound production denial is accepted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub production: Option<crate::fabric_consistency::raft::source::AdmissionFiles>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadinessEvidence {
    pub schema: String,
    pub node_id: String,
    pub endpoint: String,
    pub grant_ref: String,
    pub generation: u64,
    pub source_binding_ref: String,
    pub startup_ref: String,
    pub health_ref: String,
    pub probe_ref: String,
    pub signed_probe: crate::live_reliability::authority::SignedProbe,
    pub experimental_ready: bool,
    pub production_admitted: bool,
    /// The live Raft production-admission decision receipt the readiness probe reported under.
    pub production_admission_ref: String,
}

// r[impl molten.testing.live_reliability_evidence]
// r[impl molten.consensus.live_recovery]
pub fn validate(
    endpoints: &std::collections::BTreeSet<String>,
    expected: &std::collections::BTreeMap<String, ExpectedReadiness>,
    evidence: &std::collections::BTreeMap<String, ReadinessEvidence>,
) -> Result<(), crate::live_reliability::evidence::Issue> {
    let issue = crate::live_reliability::evidence::Issue::Recovery;
    let is_endpoint_count_bad =
        endpoints.is_empty() || endpoints.len() > molten_reliability_model_core::profile::MAX_ENDPOINTS;
    let is_map_len_mismatch = expected.len() != endpoints.len() || evidence.len() != endpoints.len();
    if is_endpoint_count_bad || is_map_len_mismatch {
        return Err(issue);
    }
    for endpoint in endpoints {
        let expected = expected.get(endpoint).ok_or(issue)?;
        let proof = evidence.get(endpoint).ok_or(issue)?;
        validate_endpoint(endpoint, expected, proof)?;
    }
    Ok(())
}

fn validate_endpoint(
    endpoint: &str,
    expected: &ExpectedReadiness,
    proof: &ReadinessEvidence,
) -> Result<(), crate::live_reliability::evidence::Issue> {
    let issue = crate::live_reliability::evidence::Issue::Recovery;
    let challenge = &expected.challenge;
    let state = &expected.state;
    if !expected_probe_bounds_valid(endpoint, expected, proof) {
        return Err(issue);
    }
    // The key, nonce, current startup/health and state come from the independent expected record,
    // never from the public peer's signed payload or its claimed verifier output.
    let observed = crate::live_reliability::authority::verify_peer_probe(
        &expected.probe_public_key,
        &proof.signed_probe,
        challenge,
    )
    .map_err(|_| issue)?;
    if observed != *state || !proof_fields_match(endpoint, challenge, state, proof) {
        return Err(issue);
    }
    require_production_decision(expected, proof)?;
    let probe_ref = crate::live_reliability::profile::canonical_ref(&proof.signed_probe).map_err(|_| issue)?;
    if proof.probe_ref != probe_ref {
        return Err(issue);
    }
    debug_assert_eq!(proof.endpoint, endpoint);
    debug_assert_eq!(proof.probe_ref, probe_ref);
    Ok(())
}

fn expected_probe_bounds_valid(endpoint: &str, expected: &ExpectedReadiness, proof: &ReadinessEvidence) -> bool {
    let challenge = &expected.challenge;
    let state = &expected.state;
    let is_fields_ok = [
        &challenge.node_id,
        &challenge.endpoint,
        &challenge.source_binding_ref,
        &challenge.startup_ref,
        &challenge.health_ref,
        &state.grant_ref,
        &state.group_ref,
        &state.membership_ref,
        &state.transport_session_ref,
        &state.bootstrap_ref,
    ]
    .iter()
    .all(|v| !v.is_empty() && v.len() <= 512);
    let is_challenge_ok = challenge.endpoint == endpoint && challenge.nonce != [0; 32];
    let is_state_ok = state.generation != 0 && state.ready;
    let is_key_sig_ok = !expected.probe_public_key.is_empty()
        && expected.probe_public_key.len() <= 128
        && proof.signed_probe.signature.len() == 64;
    let is_valid = is_challenge_ok && is_state_ok && is_key_sig_ok && is_fields_ok;
    debug_assert!(!is_valid || state.generation != 0);
    debug_assert!(!is_valid || proof.signed_probe.signature.len() == 64);
    is_valid
}

fn proof_fields_match(
    endpoint: &str,
    challenge: &crate::live_reliability::authority::Challenge,
    state: &crate::live_reliability::authority::ProbeState,
    proof: &ReadinessEvidence,
) -> bool {
    let is_identity_ok = proof.schema == "molten.experimental-readiness.v1"
        && proof.node_id == challenge.node_id
        && proof.endpoint == endpoint;
    let is_binding_ok = proof.source_binding_ref == challenge.source_binding_ref
        && proof.startup_ref == challenge.startup_ref
        && proof.health_ref == challenge.health_ref;
    let is_state_ok =
        proof.grant_ref == state.grant_ref && proof.generation == state.generation && proof.experimental_ready;
    is_identity_ok && is_binding_ok && is_state_ok
}

/// The proof must report exactly the live Raft production denial, or exactly the admitting
/// decision the importer re-derives from its own source for its environment on the startup source
/// binding its independent challenge names.
// r[impl molten.fabric_consistency.production_admission_consumers]
fn require_production_decision(
    expected: &ExpectedReadiness,
    proof: &ReadinessEvidence,
) -> Result<(), crate::live_reliability::evidence::Issue> {
    let issue = crate::live_reliability::evidence::Issue::Recovery;
    let is_production_denied = crate::fabric_consistency::raft::is_production_denial(
        crate::fabric_consistency::raft::ProductionClaim::from(proof.production_admitted),
        &proof.production_admission_ref,
    )
    .map_err(|_| issue)?;
    if is_production_denied {
        return Ok(());
    }
    let Some(files) = &expected.production else {
        return Err(issue);
    };
    require_admitted_production(files, &expected.challenge.source_binding_ref, proof)
}

/// The decision `files` yields on `source_binding_ref` must admit, and the proof must claim exactly
/// it.
// r[impl molten.fabric_consistency.production_admission_source_binding]
pub(crate) fn require_admitted_production(
    files: &crate::fabric_consistency::raft::source::AdmissionFiles,
    source_binding_ref: &str,
    proof: &ReadinessEvidence,
) -> Result<(), crate::live_reliability::evidence::Issue> {
    let issue = crate::live_reliability::evidence::Issue::Recovery;
    let source =
        crate::fabric_consistency::raft::source::VerifiedAdmission::verify(files.clone()).map_err(|_| issue)?;
    let pinned = crate::fabric_consistency::raft::source::PinnedProductionAdmission::pin(source, source_binding_ref)
        .map_err(|_| issue)?;
    if pinned
        .admits(
            crate::fabric_consistency::raft::ProductionClaim::from(proof.production_admitted),
            &proof.production_admission_ref,
        )
        .map_err(|_| issue)?
    {
        return Ok(());
    }
    Err(issue)
}

#[cfg(test)]
#[path = "evidenceproof/tests.rs"]
pub(crate) mod tests;
