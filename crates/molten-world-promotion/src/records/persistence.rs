use super::*;

pub const WORLD_PROMOTION_RECONCILIATION_SCHEMA: &str = "molten.world-promotion-reconciliation.v1";
const RECONCILIATION_RECORD: &str = "world-promotion-reconciliation";

pub fn canonical_persistence(
    plan: &WorldPromotionPlan,
    persistence: &WorldPromotionPersistence,
) -> molten_node_host::error::Result<CanonicalWorldPromotionRecord> {
    require_non_claims(&persistence.non_claims)?;
    canonical(molten_preserves_shell::record(RECONCILIATION_RECORD, vec![
        molten_preserves_shell::string(WORLD_PROMOTION_RECONCILIATION_SCHEMA),
        named("plan-ref", string(plan.plan_ref.as_str())),
        named("state", string(persistence_state(persistence.shared.state()))),
        named("quarantine", string(quarantine(persistence.shared.quarantine()))),
        named("dispatch-eligible", boolean(persistence.dispatch_eligible)),
        named("mutation-authorized-by-evidence", boolean(persistence.mutation_authorized_by_evidence)),
        non_claims(),
    ]))
}

fn persistence_state(state: transactional_reconciliation_core::PersistenceState) -> &'static str {
    match state {
        transactional_reconciliation_core::PersistenceState::NotPublished => "not-published",
        transactional_reconciliation_core::PersistenceState::Published => "published",
        transactional_reconciliation_core::PersistenceState::PublicationUnknown => "publication-unknown",
        transactional_reconciliation_core::PersistenceState::Conflicting => "conflicting",
    }
}

fn quarantine(status: transactional_reconciliation_core::QuarantineStatus) -> &'static str {
    match status {
        transactional_reconciliation_core::QuarantineStatus::Clear => "clear",
        transactional_reconciliation_core::QuarantineStatus::Quarantined(
            transactional_reconciliation_core::QuarantineReason::CommitOutcomeUnknown,
        ) => "commit-outcome-unknown",
        transactional_reconciliation_core::QuarantineStatus::Quarantined(
            transactional_reconciliation_core::QuarantineReason::RepairReported,
        ) => "repair-reported",
        transactional_reconciliation_core::QuarantineStatus::Quarantined(
            transactional_reconciliation_core::QuarantineReason::Corrupt,
        ) => "corrupt",
        transactional_reconciliation_core::QuarantineStatus::Quarantined(
            transactional_reconciliation_core::QuarantineReason::Missing,
        ) => "missing",
        transactional_reconciliation_core::QuarantineStatus::Quarantined(
            transactional_reconciliation_core::QuarantineReason::Inconsistent,
        ) => "inconsistent",
    }
}
