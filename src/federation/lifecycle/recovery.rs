const MAX_CHECKPOINT_BYTES: u64 = 32 * 1024 * 1024;

pub(super) fn save(
    service: &super::Service,
    sequence: u64,
    session: &molten_core::federation::Session,
    scope: &crate::node_state::Scope,
) -> crate::failures::Result<()> {
    let is_terminal = matches!(
        session.phase,
        molten_core::federation::SessionPhase::Committed | molten_core::federation::SessionPhase::Denied
    );
    let active_count = service
        .active
        .len()
        .saturating_sub(usize::from(service.active.contains_key(&session.session_ref)))
        .saturating_add(usize::from(!is_terminal));
    if active_count > service.manifest.bounds().concurrent_sessions {
        return Err(invalid("active checkpoint exceeds session bound"));
    }
    let before = service.active.values().filter(|prior| prior.session_ref < session.session_ref);
    let after = service.active.values().filter(|prior| prior.session_ref > session.session_ref);
    let sessions = before.chain((!is_terminal).then_some(session)).chain(after);
    let value = crate::codec::record("federation-recovery-v1", vec![
        crate::codec::string(service.manifest.manifest_ref()),
        crate::codec::u64_value(service.host.state().generation.get()),
        crate::codec::u64_value(sequence),
        crate::codec::sequence(sessions.map(super::checkpoint::encode).collect()),
    ]);
    let bytes = crate::codec::canonical_bytes(&value)?;
    if u64::try_from(bytes.len()).map_err(|_| invalid("checkpoint byte overflow"))? > MAX_CHECKPOINT_BYTES {
        return Err(invalid("checkpoint exceeds retained byte bound"));
    }
    debug_assert!(active_count <= service.manifest.bounds().concurrent_sessions);
    debug_assert!(u64::try_from(bytes.len()).is_ok_and(|length| length <= MAX_CHECKPOINT_BYTES));
    scope.write(&path()?, &bytes)
}

pub(super) fn restore(service: &mut super::Service, scope: &crate::node_state::Scope) -> crate::failures::Result<()> {
    if !scope.try_exists(&path()?)? {
        return Ok(());
    }
    let value = crate::codec::parse_canonical_bytes(&scope.read(&path()?, MAX_CHECKPOINT_BYTES)?)?;
    let fields = value
        .collect_simple_record("federation-recovery-v1", Some(4))
        .ok_or_else(|| invalid("malformed federation checkpoint"))?;
    if super::checkpoint::string(&fields[0])? != service.manifest.manifest_ref()
        || super::checkpoint::integer(&fields[1])? != service.host.state().generation.get()
    {
        return Err(invalid("checkpoint manifest or generation is fenced"));
    }
    let mut active = std::collections::BTreeMap::new();
    for value in super::checkpoint::items(&fields[3], service.manifest.bounds().concurrent_sessions)? {
        let session = super::checkpoint::decode(&crate::codec::value_to_iovalue(&value), service.manifest.bounds())?;
        let is_fenced_or_terminal = session.generation != service.host.state().generation.get()
            || matches!(
                session.phase,
                molten_core::federation::SessionPhase::Committed | molten_core::federation::SessionPhase::Denied
            );
        let is_unconfigured = !service
            .manifest
            .peers()
            .iter()
            .any(|peer| peer.peer_ref == session.plan.peer_ref && peer.signer_ref == session.plan.signer_ref);
        if is_fenced_or_terminal || is_unconfigured || active.insert(session.session_ref.clone(), session).is_some() {
            return Err(invalid("checkpoint session is fenced, terminal, duplicate or not configured"));
        }
    }
    service.status_sequence = super::checkpoint::integer(&fields[2])?;
    service.active = active;
    debug_assert!(service.active.len() <= service.manifest.bounds().concurrent_sessions);
    debug_assert!(service.active.values().all(|session| session.generation == service.host.state().generation.get()));
    Ok(())
}
fn path() -> crate::failures::Result<crate::node_state::RelativePath> {
    crate::node_state::RelativePath::parse("federation-recovery.preserves")
}
fn invalid(message: &str) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(message)
}
