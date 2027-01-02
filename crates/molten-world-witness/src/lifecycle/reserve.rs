pub(crate) fn acquire<T: crate::provider::Transport, P: crate::provider::Ports>(
    store: &mut crate::store::Database<'_>,
    provider: &mut crate::provider::Index<T, P>,
    stage: &super::durable::Stage,
) -> molten_node_host::error::Result<Option<crate::provider::Reservation>> {
    if let Some(bytes) = store.reservation(&stage.operation_ref)? {
        return serde_json::from_slice(&bytes).map(Some).map_err(crate::store::failure);
    }
    let minimum = match &stage.staged.retained {
        molten_core::world_witness::RetainedWitnessState::Present(highest) => highest.checkpoint.revision,
        molten_core::world_witness::RetainedWitnessState::Empty
        | molten_core::world_witness::RetainedWitnessState::Missing => 0,
    };
    // The fresh signed query, not the head generation, selects the external ordinal.
    let observation = provider.query(minimum).map_err(crate::store::failure)?;
    let claim =
        crate::provider::ordinal::plan(&observation.snapshot, &candidate(stage)?).map_err(crate::store::failure)?;
    let result = provider.reserve(observation.snapshot.revision, claim);
    let reservation = match result {
        Ok(reservation) => reservation,
        Err(error) => {
            if let Some(reservation) = &error.reservation {
                let bytes = serde_json::to_vec(reservation).map_err(crate::store::failure)?;
                // An unrecorded partial reservation leaves the outcome uncertain, never denied.
                if store.save_reservation(&stage.operation_ref, &bytes).is_err() {
                    return Ok(None);
                }
            }
            return if error.kind == crate::provider::ErrorKind::Uncertain {
                Ok(None)
            } else {
                Err(crate::store::failure(error))
            };
        }
    };
    let bytes = serde_json::to_vec(&reservation).map_err(crate::store::failure)?;
    if store.save_reservation(&stage.operation_ref, &bytes).is_err() {
        return Ok(None);
    }
    debug_assert!(!bytes.is_empty());
    debug_assert!(reservation.revision >= observation.snapshot.revision);
    Ok(Some(reservation))
}

pub(crate) fn candidate(
    stage: &super::durable::Stage,
) -> molten_node_host::error::Result<crate::provider::ordinal::Candidate> {
    let predecessor = match &stage.staged.retained {
        molten_core::world_witness::RetainedWitnessState::Present(highest) => {
            Some(crate::provider::normalize::claim_digest(&highest.subject.claim_ref).map_err(crate::store::failure)?)
        }
        molten_core::world_witness::RetainedWitnessState::Empty
        | molten_core::world_witness::RetainedWitnessState::Missing => None,
    };
    Ok(crate::provider::ordinal::Candidate {
        digest: crate::provider::normalize::claim_digest(&stage.staged.transition.claim_ref)
            .map_err(crate::store::failure)?,
        predecessor,
    })
}
