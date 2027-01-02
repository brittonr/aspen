/// Maximum ledger file size admitted during read/write (1 MiB).
const MAX_COMPUTE_LEDGER_BYTES: u64 = 1_048_576;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct PersistedClaim {
    pub(super) pool_id: String,
    pub(super) quantity: u64,
}

const fn absent_cgroup_name() -> Option<String> {
    None
}

const fn empty_env_vars() -> std::collections::BTreeMap<String, String> {
    std::collections::BTreeMap::new()
}

/// Durable reservation record persisted under `<state-root>/compute-reservations.json`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PersistedReservation {
    pub allocation_id: String,
    pub host_id: String,
    pub view_id: String,
    pub consumer_id: String,
    pub operation_id: String,
    pub valid_until: u64,
    pub backend_ref: String,
    #[serde(default = "absent_cgroup_name")]
    pub cgroup_name: Option<String>,
    #[serde(default = "empty_env_vars")]
    pub env_vars: std::collections::BTreeMap<String, String>,
    pub(super) claims: Vec<PersistedClaim>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct PersistedLedger {
    schema: String,
    reservations: Vec<PersistedReservation>,
}

pub(super) fn persisted_to_allocation(
    rec: &PersistedReservation,
    probed: &molten::compute_capacity::ProbedHostResources,
) -> molten::compute_capacity::Allocation {
    debug_assert!(!rec.allocation_id.is_empty());
    debug_assert!(!probed.offer.host_id.is_empty());
    let granularity = probed
        .offer
        .views
        .iter()
        .find(|v| v.id == rec.view_id)
        .map_or(molten::compute_capacity::Granularity::Partition, |v| v.granularity);
    molten::compute_capacity::Allocation {
        schema: String::from(molten::compute_capacity::RESERVATION_SCHEMA),
        id: rec.allocation_id.clone(),
        host_id: rec.host_id.clone(),
        host_incarnation: probed.offer.host_incarnation.clone(),
        device_incarnation: probed.offer.device_incarnation.clone(),
        offer_revision: probed.offer.revision,
        topology_generation: probed.offer.topology_generation,
        charge_cursor: 1,
        charge_at: probed.offer.observed_at,
        valid_until: rec.valid_until,
        authority_ids: vec![probed.offer.host_id.clone()],
        view_id: rec.view_id.clone(),
        granularity,
        consumer_id: rec.consumer_id.clone(),
        operation_id: rec.operation_id.clone(),
        attempt_id: String::from("attempt-1"),
        owner_generation: 1,
        grant_ref: probed.inventory_ref.clone(),
        claims: rec
            .claims
            .iter()
            .map(|c| molten::compute_capacity::Claim {
                pool_id: c.pool_id.clone(),
                quantity: c.quantity,
            })
            .collect(),
        serving_allocation_id: None,
        kind: molten::compute_capacity::AllocationKind::Execution,
        status: molten::compute_capacity::ReservationStatus::Active,
        enforcement: molten::compute_capacity::EnforcementStrength::BackendFenced,
        activation_backend_ref: Some(rec.backend_ref.clone()),
    }
}

/// Strictly read-only load of unexpired reservations from `<state-root>/compute-reservations.json`.
///
/// Never creates files, directories, or lockfiles inside `state_root`.
pub fn load_live_reservations_readonly(
    state_root: &std::path::Path,
    now_epoch: u64,
) -> molten::failures::Result<Vec<PersistedReservation>> {
    let root = molten_node_host::node_state::DirectoryRoot::open_existing(state_root)?;
    let rel = molten_node_host::node_state::RelativePath::parse(super::COMPUTE_LEDGER_FILENAME)?;
    if !root.try_exists(&rel)? {
        return Ok(Vec::new());
    }
    let bytes = root.read(&rel, MAX_COMPUTE_LEDGER_BYTES)?;
    let ledger: PersistedLedger = serde_json::from_slice(&bytes)
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("corrupt compute ledger: {err}")))?;
    if ledger.reservations.len() > molten::compute_capacity::MAX_ITEMS {
        return Err(molten::failures::Failure::invalid_harness("compute reservation ledger exceeds MAX_ITEMS bound"));
    }
    Ok(ledger.reservations.into_iter().filter(|r| r.valid_until > now_epoch).collect())
}

pub(super) fn persist_live_reservations(
    state_root: &std::path::Path,
    reservations: Vec<PersistedReservation>,
) -> molten::failures::Result<()> {
    let root = molten_node_host::node_state::DirectoryRoot::open_existing(state_root)?;
    let rel = molten_node_host::node_state::RelativePath::parse(super::COMPUTE_LEDGER_FILENAME)?;
    let ledger = PersistedLedger {
        schema: String::from("molten.compute.ledger.v1"),
        reservations,
    };
    let bytes = serde_json::to_vec_pretty(&ledger)
        .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    let byte_len = u64::try_from(bytes.len()).map_err(|_| {
        molten::failures::Failure::invalid_harness("serialized compute ledger exceeds maximum size bound")
    })?;
    if byte_len > MAX_COMPUTE_LEDGER_BYTES {
        return Err(molten::failures::Failure::invalid_harness("serialized compute ledger exceeds maximum size bound"));
    }
    root.publish(&rel, &bytes)
}
