// r[impl molten.federated_pull_runtime.status_evidence]
pub fn session_value(session: &molten_core::federation::Session) -> crate::failures::Result<preserves::IOValue> {
    let lengths = [
        session.plan.missing.len(),
        session.plan.conflicts.len(),
        session.verified.len(),
        session.admitted.len(),
        session.committed.len(),
        session.evidence_refs.len(),
    ];
    if lengths.iter().any(|length| *length > molten_core::federation::MAX_FEDERATION_ENTRIES) {
        return Err(crate::failures::Failure::invalid_harness("federation status exceeds retained bounds"));
    }
    let phase = match session.phase {
        molten_core::federation::SessionPhase::Planned => "planned",
        molten_core::federation::SessionPhase::Fetching => "fetching",
        molten_core::federation::SessionPhase::Verified => "verified",
        molten_core::federation::SessionPhase::Admitted => "admitted",
        molten_core::federation::SessionPhase::Committed => "committed",
        molten_core::federation::SessionPhase::Denied => "denied",
    };
    debug_assert!(session.plan.missing.len() <= molten_core::federation::MAX_FEDERATION_ENTRIES);
    debug_assert!(!phase.is_empty());
    Ok(crate::codec::record("federation-status-v1", vec![
        crate::codec::string(&session.session_ref),
        crate::codec::u64_value(session.generation),
        crate::codec::string(&session.plan.peer_ref),
        crate::codec::string(phase),
        crate::codec::u64_value(session.plan.deadline),
        crate::codec::string(&session.plan.signer_ref),
        crate::codec::u64_value(session.plan.inventory_issued_at),
        crate::codec::u64_value(session.plan.inventory_expires_at),
        crate::codec::sequence(
            session.plan.missing.iter().map(|entry| crate::codec::string(&entry.head_ref)).collect(),
        ),
        refs(&session.verified),
        refs(&session.admitted),
        refs(&session.committed),
        crate::codec::sequence(
            session
                .plan
                .conflicts
                .iter()
                .map(|conflict| {
                    crate::codec::record("federation-conflict-v1", vec![
                        crate::codec::string(&conflict.local_ref),
                        crate::codec::string(&conflict.remote.head_ref),
                        crate::codec::string(&conflict.remote.ancestry_ref),
                        crate::codec::string(&conflict.remote.policy_ref),
                    ])
                })
                .collect(),
        ),
        crate::codec::u64_value(session.plan.bytes),
        crate::codec::u64_value(session.plan.dag_nodes),
        crate::codec::u64_value(session.plan.chunks),
        refs(&session.evidence_refs),
        crate::codec::string("local bounded observation; no permanent convergence or remote correctness"),
    ]))
}

// r[impl molten.federated_pull_runtime.status_evidence]
pub fn peers_value(
    peers: &[molten_core::federation::PeerHint],
    now: u64,
) -> crate::failures::Result<preserves::IOValue> {
    if peers.len() > molten_core::federation::MAX_FEDERATION_PEERS {
        return Err(crate::failures::Failure::invalid_harness("federation peer status exceeds bound"));
    }
    let value = crate::codec::record("federation-peers-v1", vec![crate::codec::sequence(
        peers
            .iter()
            .map(|peer| {
                crate::codec::record("candidate-peer", vec![
                    crate::codec::string(&peer.peer_ref),
                    crate::codec::string(&peer.signer_ref),
                    crate::codec::string(if peer.observed_at <= now && now <= peer.expires_at {
                        "fresh"
                    } else {
                        "stale"
                    }),
                    crate::codec::u64_value(peer.observed_at),
                    crate::codec::u64_value(peer.expires_at),
                    crate::codec::string(if peer.available {
                        "observed-available"
                    } else {
                        "unavailable"
                    }),
                    crate::codec::string("hint-only; no import, merge, install, pin, or execution authority"),
                ])
            })
            .collect(),
    )]);
    debug_assert!(peers.len() <= molten_core::federation::MAX_FEDERATION_PEERS);
    debug_assert!(value.is_record());
    Ok(value)
}
fn refs(values: &[String]) -> preserves::IOValue {
    crate::codec::sequence(values.iter().map(crate::codec::string).collect())
}

#[derive(Debug, Clone, Copy)]
pub struct DenialInput<'a> {
    pub subject: &'a str,
    pub generation: u64,
    pub reason: &'a str,
    pub now: u64,
}

/// Closed diagnostic vocabulary: never persist adapter errors, payload bytes, endpoints or secrets.
pub fn terminal_denial(input: DenialInput<'_>) -> crate::failures::Result<preserves::IOValue> {
    let DenialInput {
        subject,
        generation,
        reason,
        now,
    } = input;
    crate::codec::validate_content_ref(subject)?;
    if !matches!(
        reason,
        "deadline"
            | "inventory-rejected"
            | "generation-fenced"
            | "resource-exhausted"
            | "corrupt-content"
            | "signature-rejected"
            | "unsolicited-push"
            | "conflict"
            | "partition"
    ) {
        return Err(crate::failures::Failure::invalid_harness("unknown federation denial class"));
    }
    debug_assert!(!subject.is_empty());
    debug_assert!(!reason.is_empty());
    Ok(crate::codec::record("federation-terminal-denial-v1", vec![
        crate::codec::string(subject),
        crate::codec::u64_value(generation),
        crate::codec::string(reason),
        crate::codec::u64_value(now),
        crate::codec::string("local terminal observation; no authority or remote correctness claim"),
    ]))
}

/// Local dataspace assertion only; applying it grants no remote or import authority.
pub fn session_assertion(
    manifest: &crate::mesh::admission::Manifest,
    session: &molten_core::federation::Session,
) -> crate::failures::Result<crate::engine::RuntimeAssertion> {
    if manifest.generation() != session.generation {
        return Err(crate::failures::Failure::invalid_harness("federation status assertion generation is fenced"));
    }
    Ok(crate::engine::RuntimeAssertion {
        actor: manifest.extension().manifest().service_id.clone(),
        value: crate::engine::runtime_value(&session_value(session)?)?,
        facet: None,
    })
}
