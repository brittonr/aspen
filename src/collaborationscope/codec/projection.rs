use super::super::*;

fn reference<D: molten_core::nominal::ReferenceDomain>(
    value: &preserves::IOValue,
) -> crate::failures::Result<molten_core::nominal::CanonicalRef<D>> {
    molten_core::nominal::CanonicalRef::new(super::super::codec::decode::string(value)?)
        .map_err(|_| denied(Denial::Domain))
}

pub fn parse_audience(value: &preserves::IOValue) -> crate::failures::Result<AudienceRequest> {
    let f = super::super::codec::decode::fields(value, "scope-audience-request-v1", 15)?;
    let mut audience = std::collections::BTreeSet::new();
    for value in super::super::codec::decode::items(&f[5], MAX_MEMBERS)? {
        if !audience.insert(reference(&value)?) {
            return Err(denied(Denial::Conflict));
        }
    }
    if audience.is_empty() {
        return Err(denied(Denial::Bound));
    }
    debug_assert_eq!(f.len(), 15);
    debug_assert!(audience.len() <= MAX_MEMBERS);
    Ok(AudienceRequest {
        reference: RequestRef::new(crate::codec::canonical_hash(value)?).map_err(|_| denied(Denial::Domain))?,
        scope: reference(&f[0])?,
        scope_revision: super::super::codec::decode::integer(&f[1])?,
        membership_epoch: super::super::codec::decode::integer(&f[2])?,
        binding: reference(&f[3])?,
        resource: reference(&f[4])?,
        audience,
        ability: parse_ability(&f[6])?,
        target: super::super::codec::decode::option(&f[7])?
            .map(ScopeRef::new)
            .transpose()
            .map_err(|_| denied(Denial::Domain))?,
        target_revision: super::super::codec::decode::expiration(&f[8])?,
        target_membership_epoch: super::super::codec::decode::expiration(&f[9])?,
        scope_policy: reference(&f[10])?,
        resource_policy: reference(&f[11])?,
        organization_floor: super::super::codec::decode::option(&f[12])?
            .map(molten_core::nominal::PolicyRef::new)
            .transpose()
            .map_err(|_| denied(Denial::Domain))?,
        consent: super::super::codec::decode::option(&f[13])?
            .map(DecisionRef::new)
            .transpose()
            .map_err(|_| denied(Denial::Domain))?,
        currentness: parse_currentness(&f[14])?,
    })
}

/// Parsing a snapshot establishes only its content-free shape and exact identity.
/// Protected consumers still need the current shell admission boundary.
// r[impl molten.collaboration_scope.safe_projection]
pub fn decode_snapshot(bytes: &[u8]) -> crate::failures::Result<ScopeAdmissionSnapshot> {
    if bytes.len() as u64 > MAX_RECORD_BYTES {
        return Err(denied(Denial::Bound));
    }
    let value = crate::codec::parse_canonical_bytes(bytes)?;
    let f = super::super::codec::decode::fields(&value, "scope-admission-snapshot-v1", 5)?;
    if super::super::codec::decode::string(&f[4])? != "one-request-evidence-not-bearer-authority" {
        return Err(denied(Denial::Domain));
    }
    let request = parse_audience(&f[0])?;
    if request.reference != reference(&f[1])? {
        return Err(denied(Denial::Domain));
    }
    let snapshot = ScopeAdmissionSnapshot {
        request,
        state: reference(&f[2])?,
        decisions: super::super::codec::decode::items(&f[3], MAX_MEMBERS * 5)?
            .iter()
            .map(parse_decision)
            .collect::<crate::failures::Result<Vec<_>>>()?,
    };
    if crate::codec::canonical_bytes(&snapshot_value(&snapshot))? != bytes {
        return Err(denied(Denial::Domain));
    }
    debug_assert!(bytes.len() as u64 <= MAX_RECORD_BYTES);
    debug_assert!(!snapshot.request.audience.is_empty());
    Ok(snapshot)
}

#[octet::sealed_enum]
pub enum Consumer {
    Lattice,
    Animus,
    Tile,
}

impl Consumer {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Lattice => "lattice-effect-attempt",
            Self::Animus => "animus-context-refs",
            Self::Tile => "tile-read-only-status",
        }
    }
}

// r[impl molten.collaboration_scope.safe_projection]
pub fn consumer_value(
    snapshot: &ScopeAdmissionSnapshot,
    consumer: Consumer,
) -> crate::failures::Result<preserves::IOValue> {
    let audience = crate::codec::record("collaboration-audience-v1", vec![crate::codec::sequence(
        snapshot.request.audience.iter().map(|subject| crate::codec::string(subject.as_str())).collect(),
    )]);
    Ok(crate::codec::record("collaboration-consumer-view-v1", vec![
        crate::codec::string(consumer.as_str()),
        crate::codec::string(snapshot_ref(snapshot)?.as_str()),
        crate::codec::string(snapshot.request.scope.as_str()),
        crate::codec::string(snapshot.request.resource.as_str()),
        crate::codec::string(snapshot.request.binding.as_str()),
        crate::codec::string(snapshot.request.reference.as_str()),
        crate::codec::string(crate::codec::canonical_hash(&audience)?),
        crate::codec::u64_value(snapshot.request.scope_revision),
        crate::codec::u64_value(snapshot.request.membership_epoch),
        crate::codec::string(snapshot.request.ability.as_str()),
        crate::codec::string("revalidate-before-effect-not-bearer-authority"),
    ]))
}
