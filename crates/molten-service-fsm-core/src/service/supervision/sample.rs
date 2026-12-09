//! The deterministic `svc:web` supervision suite the CLI fixture and the tests run.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::intake::*;
use super::types::*;
use crate::error::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::service_records::*;

/// The fixture suite: one `svc:web` manifest, two monitors, one link, a two-attempt restart
/// policy and owned state with one ref of every cleanup kind.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn supervision_fixture_suite_value() -> Result<PackedValue> {
    let refs = FixtureRefs::new();
    let restart_policy = fixture_restart_policy(&refs, 0)?;
    let manifest = fixture_manifest(&refs, canonical_hash(&restart_policy))?;
    let owned_state = fixture_owned_state(canonical_hash(&manifest))?;
    service_supervision_suite_value(&ServiceSupervisionSuiteInput {
        manifest,
        links: vec![fixture_link(&refs.policy_ref)?],
        monitors: fixture_monitors(&refs.policy_ref)?,
        restart_policy,
        owned_state,
        restart_attempt: 0,
        logical_step: 0,
        evidence: refs.evidence(),
    })
}

/// The synthetic refs the fixture binds.
#[derive(Debug, Clone)]
pub(super) struct FixtureRefs {
    pub(super) authority_ref: String,
    pub(super) resource_ref: String,
    pub(super) retention_ref: String,
    pub(super) effect_ref: String,
    pub(super) policy_ref: String,
}

impl FixtureRefs {
    pub(super) fn new() -> Self {
        Self {
            authority_ref: synthetic_ref("authority"),
            resource_ref: synthetic_ref("resource"),
            retention_ref: synthetic_ref("retention"),
            effect_ref: synthetic_ref("effect-log"),
            policy_ref: synthetic_ref("policy"),
        }
    }

    fn evidence(self) -> ServiceSupervisionEvidenceInput {
        ServiceSupervisionEvidenceInput {
            authority_refs: vec![self.authority_ref],
            resource_refs: vec![self.resource_ref],
            revocation_refs: Vec::new(),
            retention_policy_refs: vec![self.retention_ref],
            prior_lifecycle_refs: vec![synthetic_ref("prior-lifecycle")],
            effect_log_refs: vec![self.effect_ref],
        }
    }
}

/// The `restart:web` policy: two attempts in an eight-step window, `backoff_steps` apart.
pub(super) fn fixture_restart_policy(refs: &FixtureRefs, backoff_steps: u64) -> Result<PackedValue> {
    service_restart_policy_value(&ServiceRestartPolicyInput {
        policy_id: "restart:web".to_string(),
        max_attempts: 2,
        window_steps: 8,
        backoff_steps,
        resource_refs: vec![refs.resource_ref.clone()],
    })
}

pub(super) fn fixture_manifest(refs: &FixtureRefs, restart_policy_ref: String) -> Result<PackedValue> {
    service_manifest_value(&ServiceManifestInput {
        service_id: "svc:web".to_string(),
        owner_authority_ref: refs.authority_ref.clone(),
        target_ref: synthetic_ref("target"),
        dependencies: Vec::new(),
        provided_assertion_refs: vec![synthetic_ref("ready-pattern")],
        restart_policy_ref,
        policy_refs: vec![refs.policy_ref.clone()],
        resource_refs: vec![refs.resource_ref.clone()],
        effect_profile_refs: vec![refs.effect_ref.clone()],
    })
}

/// Two failure monitors of `svc:web`, listed out of monitor-ref order.
pub(super) fn fixture_monitors(policy_ref: &str) -> Result<Vec<PackedValue>> {
    let monitor = |monitor_id: &str, observer: &str| {
        service_monitor_value(&ServiceMonitorInput {
            monitor_id: monitor_id.to_string(),
            service_id: "svc:web".to_string(),
            observer_ref: synthetic_ref(observer),
            notification_policy: "failure".to_string(),
            policy_refs: vec![policy_ref.to_string()],
        })
    };
    Ok(vec![
        monitor("monitor:web:b", "observer-b")?,
        monitor("monitor:web:a", "observer-a")?,
    ])
}

pub(super) fn fixture_link(policy_ref: &str) -> Result<PackedValue> {
    service_link_value(&ServiceLinkInput {
        supervisor_id: "supervisor:web".to_string(),
        parent_service_id: "svc:web".to_string(),
        child_service_id: "svc:web".to_string(),
        propagation: "restart".to_string(),
        policy_refs: vec![policy_ref.to_string()],
    })
}

pub(super) fn fixture_owned_state(manifest_ref: String) -> Result<PackedValue> {
    service_owned_state_value(&ServiceOwnedStateInput {
        service_id: "svc:web".to_string(),
        manifest_ref: Some(manifest_ref),
        owned_assertion_refs: vec![synthetic_ref("readiness")],
        observer_refs: vec![synthetic_ref("observer-registration")],
        live_ref_refs: vec![synthetic_ref("live-ref")],
        exposed_ref_refs: vec![synthetic_ref("exposed-ref")],
        pending_effect_refs: vec![synthetic_ref("pending-effect")],
        foreign_ref_claims: Vec::new(),
    })
}

fn synthetic_ref(label: &str) -> String {
    canonical_hash(&record("service-supervision-fixture-ref", vec![string(label)]))
}
