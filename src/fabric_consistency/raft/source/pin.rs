//! The production-admission decision one service start pins. The decision receipt binds its
//! evaluation time, so a fresh decision never reproduces an earlier receipt; the service decides
//! once, persists the pin, and every consumer re-derives the receipt from the verified source at
//! the pinned time and compares it whole.

type Decision = molten_coordination_core::registry::ConsensusEngineProductionAdmissionDecision;

pub const PIN_FILE: &str = "production-admission-decision.json";
const PIN_SCHEMA: &str = "molten.production-admission-pin.v1";
const MAX_PIN_BYTES: u64 = 4096;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PersistedDecision {
    schema: String,
    environment: String,
    evaluated_at: u64,
    receipt_ref: String,
}

/// An admitting decision for a verified source's declared environment, pinned at one time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedProductionAdmission {
    source: super::VerifiedAdmission,
    evaluated_at: u64,
    decision: Decision,
}

impl PinnedProductionAdmission {
    /// Decide once for the source's environment at `evaluated_at` (Unix seconds, from an admitted
    /// clock). A denying decision, such as an expired approval, is an error.
    // r[impl molten.fabric_consistency.production_admission_consumers]
    pub fn pin(source: super::VerifiedAdmission, evaluated_at: u64) -> crate::error::Result<Self> {
        let decision = source.decide(evaluated_at)?;
        if !decision.is_admitted() {
            return Err(denied(&decision.diagnostics.join("; ")));
        }
        Ok(Self {
            source,
            evaluated_at,
            decision,
        })
    }

    /// At service start: the state root's source, checked against this node's cohort, decided at
    /// the time `clock` reads (Unix seconds, read only when a selection exists) and persisted.
    /// `None` when the node selects no environment.
    pub fn pin_at_start(
        root: &crate::node_state::DirectoryRoot,
        operator: &super::ApprovalOperator,
        cohort: &super::CohortMembership<'_>,
        clock: impl FnOnce() -> crate::error::Result<u64>,
    ) -> crate::error::Result<Option<Self>> {
        let Some(source) = super::VerifiedAdmission::load(root, operator)? else {
            return Ok(None);
        };
        source.declaration().admit_membership(cohort)?;
        let evaluated_at = clock()?;
        let pinned = Self::pin(source, evaluated_at)?;
        let record = PersistedDecision {
            schema: PIN_SCHEMA.into(),
            environment: pinned.environment().into(),
            evaluated_at,
            receipt_ref: pinned.decision.receipt_ref.clone(),
        };
        let bytes = serde_json::to_vec(&record).map_err(|error| denied(&error.to_string()))?;
        root.write(&crate::node_state::RelativePath::parse(PIN_FILE)?, &bytes)?;
        Ok(Some(pinned))
    }

    /// The decision a state root pinned, re-derived from its current source. `None` without a
    /// selection or a pin; a pin its source no longer reproduces is an error.
    pub fn load_pinned(
        root: &crate::node_state::DirectoryRoot,
        operator: &super::ApprovalOperator,
    ) -> crate::error::Result<Option<Self>> {
        let path = crate::node_state::RelativePath::parse(PIN_FILE)?;
        let Some(source) = super::VerifiedAdmission::load(root, operator)? else {
            return Ok(None);
        };
        if !root.try_exists(&path)? {
            return Ok(None);
        }
        let record: PersistedDecision =
            serde_json::from_slice(&root.read(&path, MAX_PIN_BYTES)?).map_err(|error| denied(&error.to_string()))?;
        let pinned = Self::pin(source, record.evaluated_at)?;
        if record.schema != PIN_SCHEMA
            || record.environment != pinned.environment()
            || record.receipt_ref != pinned.decision.receipt_ref
        {
            return Err(denied("the persisted pin is not the source's decision at its evaluation time"));
        }
        Ok(Some(pinned))
    }

    /// Re-derive the receipt from the verified source at the pinned time; it must be identical,
    /// admitting, and scoped to the selected environment.
    pub fn reverify(&self) -> crate::error::Result<()> {
        let decision = self.source.decide(self.evaluated_at)?;
        if decision != self.decision || !decision.is_admitted() || decision.environment != self.source.environment() {
            return Err(denied("the pinned decision receipt does not re-verify"));
        }
        Ok(())
    }

    /// Whether a claim is exactly this pinned admission.
    // r[impl molten.fabric_consistency.production_admission_consumers]
    pub fn admits(&self, admitted: bool, decision_ref: &str) -> crate::error::Result<bool> {
        self.reverify()?;
        Ok(admitted && decision_ref == self.decision.receipt_ref)
    }

    /// Bind `plan` to this pinned admission. The pin admits only the declared three-voter engine,
    /// so a plan of any other static voter count keeps its own denial and is refused.
    pub fn stamp(&self, plan: &mut super::super::ReplicaStartPlan) -> crate::error::Result<()> {
        if super::super::plan_voter_count(plan)? != super::super::StaticVoterCount::Three {
            return Err(denied("the pinned admission binds only a three-voter plan"));
        }
        self.reverify()?;
        plan.production_admitted = true;
        plan.production_admission_ref = self.decision.receipt_ref.clone();
        Ok(())
    }

    /// Whether the approval window covers `now` (Unix seconds).
    pub fn is_current(&self, now: u64) -> bool {
        let approval = self.source.approval();
        approval.approved_at <= now && now < approval.expires_at
    }

    pub fn expires_at(&self) -> u64 {
        self.source.approval().expires_at
    }

    pub fn environment(&self) -> &str {
        self.source.environment()
    }

    pub fn evaluated_at(&self) -> u64 {
        self.evaluated_at
    }

    pub fn decision(&self) -> &Decision {
        &self.decision
    }

    pub fn source(&self) -> &super::VerifiedAdmission {
        &self.source
    }
}

fn denied(message: &str) -> crate::error::Failure {
    crate::error::Failure::invalid_harness(format!("production admission not pinned: {message}"))
}
