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
pub fn observe_locator(input: LocatorInput<'_>) -> crate::failures::Result<HintEvidence> {
    crate::codec::validate_content_ref(&input.peer.peer_ref)?;
    crate::codec::validate_content_ref(&input.peer.signer_ref)?;
    crate::codec::validate_content_ref(input.subject_ref)?;
    if input.evidence_refs.len() > 64 {
        return Err(crate::failures::Failure::invalid_harness("locator evidence bound exceeded"));
    }
    for reference in input.evidence_refs {
        crate::codec::validate_content_ref(reference)?;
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
    let value = crate::codec::record("federation-locator-hint-v1", vec![
        crate::codec::string(&input.peer.peer_ref),
        crate::codec::string(&input.peer.signer_ref),
        crate::codec::string(input.subject_ref),
        crate::codec::string(source),
        crate::codec::string(freshness),
        crate::codec::u64_value(input.peer.observed_at),
        crate::codec::u64_value(input.peer.expires_at),
        crate::codec::sequence(input.evidence_refs.iter().map(crate::codec::string).collect()),
        crate::codec::string("hint-only; no import, pin, install, execute, merge, or local trust authority"),
    ]);
    Ok(HintEvidence {
        decision: "hint-only",
        evidence_ref: crate::codec::canonical_hash(&value)?,
        value,
    })
}

// r[impl molten.federated_pull_runtime.discovery_hints]
pub fn reject_locator_import(hint: &HintEvidence) -> crate::failures::Result<HintEvidence> {
    crate::codec::validate_content_ref(&hint.evidence_ref)?;
    let value = crate::codec::record("federation-locator-import-denial-v1", vec![
        crate::codec::string("deny"),
        crate::codec::string(&hint.evidence_ref),
        crate::codec::string("locator evidence cannot replace receiver planning, verification or local admission"),
    ]);
    Ok(HintEvidence {
        decision: "deny",
        evidence_ref: crate::codec::canonical_hash(&value)?,
        value,
    })
}
