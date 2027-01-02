// Capacity readback canonical projection.
use super::enums::*;
use super::*;

fn allocation_readback_value(row: &molten_core::compute_capacity::AllocationReadback) -> preserves::IOValue {
    molten_preserves_shell::record("compute-allocation-readback-v1", vec![
        molten_preserves_shell::string(&row.id),
        molten_preserves_shell::string(&row.consumer_id),
        molten_preserves_shell::u64_value(row.owner_generation),
        molten_preserves_shell::string(granularity_name(row.granularity)),
        molten_preserves_shell::string(status_name(row.status)),
        molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(row.is_logically_fenced)),
        molten_preserves_shell::string(enforcement_name(row.enforcement)),
    ])
}

fn parse_allocation_readback(value: &Field) -> Result<molten_core::compute_capacity::AllocationReadback> {
    let f = fields(value, "compute-allocation-readback-v1", 7)?;
    Ok(molten_core::compute_capacity::AllocationReadback {
        id: text(&f[0], "allocation id")?,
        consumer_id: text(&f[1], "consumer id")?,
        owner_generation: number(&f[2], "owner generation")?,
        granularity: granularity(&f[3])?,
        status: status(&f[4])?,
        is_logically_fenced: boolean(&f[5], "logically fenced")?,
        enforcement: enforcement(&f[6])?,
    })
}

fn validate_readback(readback: &molten_core::compute_capacity::CapacityReadback) -> Result<()> {
    token(NamedField {
        value: &readback.host_id,
        label: "host id",
    })?;
    bounded(&readback.qualification_refs, "qualification refs", true)?;
    if readback.revision == 0 || readback.allocations.len() > molten_core::compute_capacity::MAX_ITEMS {
        return Err(invalid("invalid readback revision or allocation bound"));
    }
    let mut seen = std::collections::BTreeSet::new();
    for row in &readback.allocations {
        token(NamedField {
            value: &row.id,
            label: "allocation id",
        })?;
        token(NamedField {
            value: &row.consumer_id,
            label: "consumer id",
        })?;
        if !seen.insert(&row.id)
            || row.owner_generation == 0
            || row.is_logically_fenced != (row.status != molten_core::compute_capacity::ReservationStatus::Released)
        {
            return Err(invalid("invalid readback owner or logical fence"));
        }
    }
    debug_assert!(readback.revision > 0);
    debug_assert_eq!(seen.len(), readback.allocations.len());
    Ok(())
}

// r[impl molten.compute_capacity.durable_reconciliation]
// r[impl molten.compute_capacity.readback]
pub fn readback(readback: &molten_core::compute_capacity::CapacityReadback) -> Result<Record> {
    validate_readback(readback)?;
    materialize(molten_preserves_shell::record(READBACK_RECORD, vec![
        molten_preserves_shell::string(&readback.host_id),
        molten_preserves_shell::u64_value(readback.revision),
        molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(readback.is_fresh)),
        molten_preserves_shell::string(health_name(readback.health)),
        strings(&readback.qualification_refs),
        molten_preserves_shell::sequence(readback.allocations.iter().map(allocation_readback_value).collect()),
    ]))
}

// r[impl molten.compute_capacity.durable_reconciliation]
// r[impl molten.compute_capacity.readback]
pub fn parse_readback(value: &preserves::IOValue) -> Result<molten_core::compute_capacity::CapacityReadback> {
    let f = fields(value.as_ref(), READBACK_RECORD, 6)?;
    let readback = molten_core::compute_capacity::CapacityReadback {
        host_id: text(&f[0], "host id")?,
        revision: number(&f[1], "revision")?,
        is_fresh: boolean(&f[2], "freshness")?,
        health: health(&f[3])?,
        qualification_refs: sequence(&f[4], "qualification refs", |v| reference(v, "qualification ref"))?,
        allocations: records(&f[5], "allocations", parse_allocation_readback)?,
    };
    validate_readback(&readback)?;
    Ok(readback)
}
