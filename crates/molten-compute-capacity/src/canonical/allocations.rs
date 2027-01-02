// Allocation canonical projection and validation.
use super::enums::*;
use super::*;

fn claim_value(claim: &molten_core::compute_capacity::Claim) -> preserves::IOValue {
    molten_preserves_shell::record("compute-claim-v1", vec![
        molten_preserves_shell::string(&claim.pool_id),
        molten_preserves_shell::u64_value(claim.quantity),
    ])
}

fn parse_claim(value: &Field) -> Result<molten_core::compute_capacity::Claim> {
    let f = fields(value, "compute-claim-v1", 2)?;
    Ok(molten_core::compute_capacity::Claim {
        pool_id: text(&f[0], "claim pool id")?,
        quantity: number(&f[1], "claim quantity")?,
    })
}

fn has_valid_allocation_envelope(allocation: &molten_core::compute_capacity::Allocation) -> bool {
    let has_valid_schema = allocation.schema == molten_core::compute_capacity::RESERVATION_SCHEMA
        && allocation.id == allocation.operation_id;
    let has_valid_epochs =
        allocation.offer_revision != 0 && allocation.topology_generation != 0 && allocation.charge_cursor != 0;
    let has_valid_lease = allocation.owner_generation != 0 && allocation.valid_until != 0;
    let has_valid_claims =
        !allocation.claims.is_empty() && allocation.claims.len() <= molten_core::compute_capacity::MAX_ITEMS;
    let has_invalid_active = allocation.status == molten_core::compute_capacity::ReservationStatus::Active
        && allocation.activation_backend_ref.is_none();
    let has_invalid_intent = allocation.status == molten_core::compute_capacity::ReservationStatus::Intent
        && allocation.activation_backend_ref.is_some();
    let has_invalid_serving = allocation.kind == molten_core::compute_capacity::AllocationKind::ServingDeployment
        && allocation.serving_allocation_id.is_some();
    if !has_valid_schema || !has_valid_epochs || !has_valid_lease {
        return false;
    }
    if !has_valid_claims || has_invalid_active || has_invalid_intent {
        return false;
    }
    debug_assert!(has_valid_schema);
    debug_assert!(has_valid_claims);
    !has_invalid_serving
}

fn validate_allocation(allocation: &molten_core::compute_capacity::Allocation) -> Result<()> {
    if !has_valid_allocation_envelope(allocation) {
        return Err(invalid("invalid compute allocation schema, generation or claim bound"));
    }
    for (value, name) in [
        (&allocation.id, "allocation id"),
        (&allocation.host_id, "host id"),
        (&allocation.host_incarnation, "host incarnation"),
        (&allocation.device_incarnation, "device incarnation"),
        (&allocation.view_id, "view id"),
        (&allocation.consumer_id, "consumer id"),
        (&allocation.operation_id, "operation id"),
        (&allocation.attempt_id, "attempt id"),
    ] {
        token(NamedField { value, label: name })?;
    }
    if let Some(id) = &allocation.serving_allocation_id {
        token(NamedField {
            value: id,
            label: "serving allocation id",
        })?;
    }
    if let Some(backend_ref) = &allocation.activation_backend_ref {
        token(NamedField {
            value: backend_ref,
            label: "activation backend ref",
        })?;
    }
    ref_token(NamedField {
        value: &allocation.grant_ref,
        label: "grant ref",
    })?;
    bounded(&allocation.authority_ids, "authority ids", false)?;
    if allocation.authority_ids.len() != allocation.claims.len()
        || allocation.authority_ids.iter().any(|id| id.is_empty())
    {
        return Err(invalid("allocation authorities must correspond to claims"));
    }
    let mut seen = std::collections::BTreeSet::new();
    if allocation.claims.iter().any(|claim| !seen.insert(&claim.pool_id)) {
        return Err(invalid("allocation claims repeat a physical pool"));
    }
    for claim in &allocation.claims {
        token(NamedField {
            value: &claim.pool_id,
            label: "claim pool id",
        })?;
        if claim.quantity == 0 {
            return Err(invalid("claim quantity must be positive"));
        }
    }
    debug_assert_eq!(seen.len(), allocation.claims.len());
    debug_assert_eq!(allocation.authority_ids.len(), allocation.claims.len());
    Ok(())
}

// r[impl molten.compute_capacity.durable_reconciliation]
// r[impl molten.compute_capacity.reservation_authority]
// r[impl molten.compute_capacity.uncertainty_release]
pub fn allocation(allocation: &molten_core::compute_capacity::Allocation) -> Result<Record> {
    validate_allocation(allocation)?;
    debug_assert!(!allocation.id.is_empty());
    debug_assert!(!allocation.claims.is_empty());
    materialize(molten_preserves_shell::record(ALLOCATION_RECORD, vec![
        molten_preserves_shell::string(&allocation.schema),
        molten_preserves_shell::string(&allocation.id),
        molten_preserves_shell::string(&allocation.host_id),
        molten_preserves_shell::string(&allocation.host_incarnation),
        molten_preserves_shell::string(&allocation.device_incarnation),
        molten_preserves_shell::u64_value(allocation.offer_revision),
        molten_preserves_shell::u64_value(allocation.topology_generation),
        molten_preserves_shell::u64_value(allocation.charge_cursor),
        molten_preserves_shell::u64_value(allocation.charge_at),
        molten_preserves_shell::u64_value(allocation.valid_until),
        strings(&allocation.authority_ids),
        molten_preserves_shell::string(&allocation.view_id),
        molten_preserves_shell::string(granularity_name(allocation.granularity)),
        molten_preserves_shell::string(&allocation.consumer_id),
        molten_preserves_shell::string(&allocation.operation_id),
        molten_preserves_shell::string(&allocation.attempt_id),
        molten_preserves_shell::u64_value(allocation.owner_generation),
        molten_preserves_shell::string(&allocation.grant_ref),
        molten_preserves_shell::sequence(allocation.claims.iter().map(claim_value).collect()),
        optional_value(allocation.serving_allocation_id.as_deref(), molten_preserves_shell::string),
        molten_preserves_shell::string(allocation_kind_name(allocation.kind)),
        molten_preserves_shell::string(status_name(allocation.status)),
        molten_preserves_shell::string(enforcement_name(allocation.enforcement)),
        optional_value(allocation.activation_backend_ref.as_deref(), molten_preserves_shell::string),
    ]))
}

// r[impl molten.compute_capacity.durable_reconciliation]
// r[impl molten.compute_capacity.reservation_authority]
pub fn parse_allocation(value: &preserves::IOValue) -> Result<molten_core::compute_capacity::Allocation> {
    let f = fields(value.as_ref(), ALLOCATION_RECORD, 24)?;
    let allocation = molten_core::compute_capacity::Allocation {
        schema: text(&f[0], "allocation schema")?,
        id: text(&f[1], "allocation id")?,
        host_id: text(&f[2], "host id")?,
        host_incarnation: text(&f[3], "host incarnation")?,
        device_incarnation: text(&f[4], "device incarnation")?,
        offer_revision: number(&f[5], "offer revision")?,
        topology_generation: number(&f[6], "topology generation")?,
        charge_cursor: number(&f[7], "charge cursor")?,
        charge_at: number(&f[8], "charge time")?,
        valid_until: number(&f[9], "valid until")?,
        authority_ids: sequence(&f[10], "authority ids", |v| text(v, "authority id"))?,
        view_id: text(&f[11], "view id")?,
        granularity: granularity(&f[12])?,
        consumer_id: text(&f[13], "consumer id")?,
        operation_id: text(&f[14], "operation id")?,
        attempt_id: text(&f[15], "attempt id")?,
        owner_generation: number(&f[16], "owner generation")?,
        grant_ref: reference(&f[17], "grant ref")?,
        claims: records(&f[18], "claims", parse_claim)?,
        serving_allocation_id: optional(&f[19], |v| text(v, "serving allocation id"))?,
        kind: allocation_kind(&f[20])?,
        status: status(&f[21])?,
        enforcement: enforcement(&f[22])?,
        activation_backend_ref: optional(&f[23], |v| text(v, "activation backend ref"))?,
    };
    validate_allocation(&allocation)?;
    debug_assert_eq!(allocation.id, allocation.operation_id);
    debug_assert!(!allocation.claims.is_empty());
    Ok(allocation)
}
