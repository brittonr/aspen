//! Reads and admits a canonical `<upgrade-plan-v1 ...>`.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The checks a plan must carry to be admitted.
const REQUIRED_PLAN_CHECKS: &[&str] = &[
    "canonical-plan-hash",
    "task-status-receipt-backed",
    "names-are-metadata",
    "structured-session-surfaces",
    "external-workflows-not-replaced",
    "no-ucm-clone",
];

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn parse_upgrade_plan(value: &PackedValue) -> Result<UpgradePlan> {
    let fields = codec::top_record(value, "upgrade-plan-v1", 12)?;
    codec::require_schema(&fields[0], UPGRADE_PLAN_SCHEMA, molten_preserves_core::view::FieldLabel("upgrade plan"))?;
    let session_id = codec::record_string(&fields[1], "session")?;
    let summary = codec::simple_record_fields(&fields[2], "summary", 2)?;
    let initiator = codec::simple_record_fields(&fields[3], "initiator", 2)?;
    let tasks = parse_tasks(&fields[6])?;
    let compatibility = parse_compatibility_window(&fields[7])?;
    let checks = codec::parse_checks(&fields[11])?;
    for expected in REQUIRED_PLAN_CHECKS {
        codec::require_check(&checks, expected, codec::FieldLabel("upgrade plan"))?;
    }
    let plan = UpgradePlan {
        plan_ref: canonical_hash(value),
        session_id,
        reason: codec::required_string(&summary[0], "upgrade reason")?,
        summary: codec::required_string(&summary[1], "upgrade summary")?,
        initiator_ref: codec::REFS.required_ref(&initiator[0], "upgrade initiator ref")?,
        capability_refs: codec::parse_ref_sequence_value(&initiator[1], "upgrade capability refs")?,
        affected_refs: codec::record_ref_sequence(&fields[4], "affected")?,
        impact_refs: codec::record_ref_sequence(&fields[5], "impact")?,
        tasks,
        compatibility,
        rollback_refs: codec::record_ref_sequence(&fields[8], "rollback-rules")?,
        policy_refs: codec::record_ref_sequence(&fields[9], "policy")?,
        evidence_refs: codec::record_ref_sequence(&fields[10], "evidence")?,
        checks,
        value: value.clone(),
    };
    super::admission::validate_parsed_plan(&plan)?;
    debug_assert!(!plan.plan_ref.is_empty());
    debug_assert!(!plan.tasks.is_empty());
    Ok(plan)
}
