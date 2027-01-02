//! The production-admission decision one service start records. The service decides once, on its
//! own admitted startup source binding and after its cohort matched the declaration, and persists
//! the outcome. An admitting decision is a pin every consumer re-derives from the verified source
//! and compares whole, so a source edited after the start cannot change what the running service
//! or a later readiness report claims. A policy that names another startup source binding, such as
//! the one before an upgrade, leaves the service in the bound denial; the persisted record then
//! carries the decision's diagnostic for the operator.

type Decision = molten_coordination_core::roster::ConsensusEngineProductionAdmissionDecision;

pub const PIN_FILE: &str = "production-admission-decision.json";
const PIN_SCHEMA: &str = "molten.production-admission-pin.v2";
const MAX_PIN_BYTES: u64 = 16 * 1024;

/// The persisted outcome of one start's decision: an admitting pin, or the denial of a policy
/// bound to another runtime.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersistedDecision {
    pub schema: String,
    pub environment: String,
    pub source_binding_ref: String,
    pub decision: String,
    pub receipt_ref: String,
    pub diagnostics: Vec<String>,
}

impl PersistedDecision {
    fn of(environment: &str, decision: &Decision) -> Self {
        Self {
            schema: PIN_SCHEMA.into(),
            environment: environment.into(),
            source_binding_ref: decision.source_binding_ref.clone().unwrap_or_default(),
            decision: decision.decision.clone(),
            receipt_ref: decision.receipt_ref.clone(),
            diagnostics: decision.diagnostics.clone(),
        }
    }
}

/// An admitting decision for a verified source's declared environment on one startup source
/// binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedProductionAdmission {
    source: super::VerifiedAdmission,
    source_binding_ref: String,
    decision: Decision,
}

impl PinnedProductionAdmission {
    /// Decide for the source's environment on `source_binding_ref`. A denying decision is an error.
    // r[impl molten.fabric_consistency.production_admission_consumers]
    pub fn pin(source: super::VerifiedAdmission, source_binding_ref: &str) -> crate::failures::Result<Self> {
        let decision = source.decide(source_binding_ref)?;
        if !decision.is_admitted() {
            return Err(denied(&decision.diagnostics.join("; ")));
        }
        Ok(Self {
            source,
            source_binding_ref: source_binding_ref.into(),
            decision,
        })
    }

    /// At service start: the state root's source, checked against this node's cohort and decided on
    /// the node's own admitted startup source binding, with the outcome persisted. `None` when the
    /// node selects no environment, and `None` when the selected policy names another startup
    /// source binding: that start keeps the bound denial and runs. A source that does not verify,
    /// a cohort that is not the declared hosts, or a policy for this binding that still denies
    /// fails the start.
    // r[impl molten.fabric_consistency.production_admission_source_binding]
    pub fn pin_at_start(
        root: &crate::node_state::DirectoryRoot,
        cohort: &super::CohortMembership<'_>,
        source_binding_ref: &str,
    ) -> crate::failures::Result<Option<Self>> {
        let Some(source) = super::VerifiedAdmission::load(root)? else {
            return Ok(None);
        };
        source.declaration().admit_membership(cohort)?;
        if source.policy().source_binding_ref != source_binding_ref {
            let denial = source.decide(source_binding_ref)?;
            persist(root, &PersistedDecision::of(source.environment(), &denial))?;
            return Ok(None);
        }
        let pinned = Self::pin(source, source_binding_ref)?;
        persist(root, &PersistedDecision::of(pinned.environment(), &pinned.decision))?;
        Ok(Some(pinned))
    }

    /// The admission a state root pinned for the node running `source_binding_ref`, re-derived from
    /// its current source. `None` without a selection or a record, or when the start recorded the
    /// denial of a policy bound to another runtime; a record its source no longer reproduces, or
    /// one made on another startup source binding, is an error.
    pub fn load_pinned(
        root: &crate::node_state::DirectoryRoot,
        source_binding_ref: &str,
    ) -> crate::failures::Result<Option<Self>> {
        let Some(source) = super::VerifiedAdmission::load(root)? else {
            return Ok(None);
        };
        let Some(record) = read_record(root)? else {
            return Ok(None);
        };
        let decision = source.decide(source_binding_ref)?;
        if record != PersistedDecision::of(source.environment(), &decision) {
            return Err(denied("the persisted record is not this node's decision from its current source"));
        }
        if !decision.is_admitted() {
            return Ok(None);
        }
        debug_assert!(decision.is_admitted());
        debug_assert!(!source_binding_ref.is_empty());
        Ok(Some(Self {
            source,
            source_binding_ref: source_binding_ref.into(),
            decision,
        }))
    }

    /// Re-derive the receipt from the verified source on the pinned binding; it must be identical,
    /// admitting, and scoped to the selected environment.
    pub fn reverify(&self) -> crate::failures::Result<()> {
        let decision = self.source.decide(&self.source_binding_ref)?;
        if decision != self.decision || !decision.is_admitted() || decision.environment != self.source.environment() {
            return Err(denied("the pinned decision receipt does not re-verify"));
        }
        Ok(())
    }

    /// Whether a claim is exactly this pinned admission.
    // r[impl molten.fabric_consistency.production_admission_consumers]
    pub fn admits(&self, claim: super::super::ProductionClaim, decision_ref: &str) -> crate::failures::Result<bool> {
        self.reverify()?;
        Ok(claim.is_admitted() && decision_ref == self.decision.receipt_ref)
    }

    /// Bind `plan` to this pinned admission. The pin admits only the declared three-voter engine,
    /// so a plan of any other static voter count keeps its own denial and is refused.
    pub fn stamp(&self, plan: &mut super::super::ReplicaStartPlan) -> crate::failures::Result<()> {
        if super::super::plan_voter_count(plan)? != super::super::StaticVoterCount::Three {
            return Err(denied("the pinned admission binds only a three-voter plan"));
        }
        self.reverify()?;
        plan.production_admitted = true;
        plan.production_admission_ref = self.decision.receipt_ref.clone();
        Ok(())
    }

    pub fn environment(&self) -> &str {
        self.source.environment()
    }

    pub fn source_binding_ref(&self) -> &str {
        &self.source_binding_ref
    }

    pub fn decision(&self) -> &Decision {
        &self.decision
    }

    pub fn source(&self) -> &super::VerifiedAdmission {
        &self.source
    }
}

/// The record a state root holds, if any.
pub fn read_record(root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<Option<PersistedDecision>> {
    let path = crate::node_state::RelativePath::parse(PIN_FILE)?;
    if !root.try_exists(&path)? {
        return Ok(None);
    }
    serde_json::from_slice(&root.read(&path, MAX_PIN_BYTES)?)
        .map(Some)
        .map_err(|error| denied(&error.to_string()))
}

fn persist(root: &crate::node_state::DirectoryRoot, record: &PersistedDecision) -> crate::failures::Result<()> {
    let bytes = serde_json::to_vec(record).map_err(|error| denied(&error.to_string()))?;
    root.write(&crate::node_state::RelativePath::parse(PIN_FILE)?, &bytes)
}

fn denied(message: &str) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(format!("production admission not pinned: {message}"))
}
