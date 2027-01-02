pub struct LocatorInput<'a> {
    pub peer: &'a molten_core::federation::PeerHint,
    pub subject_ref: &'a str,
    pub now: u64,
    pub evidence_refs: &'a [String],
}

pub struct HintEvidence {
    pub decision: &'static str,
    pub evidence_ref: String,
    pub value: preserves::IOValue,
}

// r[impl molten.federated_pull_runtime.discovery_hints]
pub fn observe_locator(input: LocatorInput<'_>) -> molten_node_host::error::Result<HintEvidence> {
    molten_preserves_shell::validate_content_ref(&input.peer.peer_ref)?;
    molten_preserves_shell::validate_content_ref(&input.peer.signer_ref)?;
    molten_preserves_shell::validate_content_ref(input.subject_ref)?;
    if input.evidence_refs.len() > 64 {
        return Err(molten_node_host::error::Failure::invalid_harness("locator evidence bound exceeded"));
    }
    for reference in input.evidence_refs {
        molten_preserves_shell::validate_content_ref(reference)?;
    }
    let source = match input.peer.source {
        molten_core::federation::LocatorSource::Static => "static",
        molten_core::federation::LocatorSource::Endpoint => "endpoint",
        molten_core::federation::LocatorSource::Gossip => "gossip",
        molten_core::federation::LocatorSource::Tracker => "tracker",
        molten_core::federation::LocatorSource::Dht => "dht",
        molten_core::federation::LocatorSource::Pkarr => "pkarr",
        molten_core::federation::LocatorSource::Probe => "probe",
        molten_core::federation::LocatorSource::Catalog => "catalog",
    };
    let freshness = if input.peer.observed_at <= input.now && input.now <= input.peer.expires_at {
        "fresh"
    } else {
        "stale"
    };
    let value = molten_preserves_shell::record("federation-locator-hint-v1", vec![
        molten_preserves_shell::string(&input.peer.peer_ref),
        molten_preserves_shell::string(&input.peer.signer_ref),
        molten_preserves_shell::string(input.subject_ref),
        molten_preserves_shell::string(source),
        molten_preserves_shell::string(freshness),
        molten_preserves_shell::u64_value(input.peer.observed_at),
        molten_preserves_shell::u64_value(input.peer.expires_at),
        molten_preserves_shell::sequence(input.evidence_refs.iter().map(molten_preserves_shell::string).collect()),
        molten_preserves_shell::string("hint-only; no import, pin, install, execute, merge, or local trust authority"),
    ]);
    let evidence_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(input.evidence_refs.len() <= 64);
    debug_assert!(!evidence_ref.is_empty());
    Ok(HintEvidence {
        decision: "hint-only",
        evidence_ref,
        value,
    })
}

// r[impl molten.federated_pull_runtime.discovery_hints]
pub fn reject_locator_import(hint: &HintEvidence) -> molten_node_host::error::Result<HintEvidence> {
    molten_preserves_shell::validate_content_ref(&hint.evidence_ref)?;
    let value = molten_preserves_shell::record("federation-locator-import-denial-v1", vec![
        molten_preserves_shell::string("deny"),
        molten_preserves_shell::string(&hint.evidence_ref),
        molten_preserves_shell::string(
            "locator evidence cannot replace receiver planning, verification or local admission",
        ),
    ]);
    Ok(HintEvidence {
        decision: "deny",
        evidence_ref: molten_preserves_shell::canonical_hash(&value)?,
        value,
    })
}
