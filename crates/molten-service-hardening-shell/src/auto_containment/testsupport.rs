#![cfg(test)]

use super::*;

pub(super) const POLICY_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
pub(super) const AUTH_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
pub(super) const WINDOW_REF: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
pub(super) const RESCUE_DIGEST: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
pub(super) const APP_DIGEST: &str = "blake3:5555555555555555555555555555555555555555555555555555555555555555";
pub(super) const TAMPERED_DIGEST: &str = "blake3:6666666666666666666666666666666666666666666666666666666666666666";

#[derive(Default)]
pub(super) struct SpyQuarantinePort {
    pub(super) quarantined_units: Vec<String>,
    pub(super) mutate_bpf_loader: bool,
}

impl UnitQuarantinePort for SpyQuarantinePort {
    fn quarantine_unit(&mut self, request: QuarantineUnitRequest<'_>) -> Result<UnitQuarantineReceipt, String> {
        self.quarantined_units.push(request.unit_name.to_owned());
        Ok(UnitQuarantineReceipt {
            unit_name: request.unit_name.to_owned(),
            cgroup_path: request.cgroup_path.to_owned(),
            authority_ref: request.authority_ref.to_owned(),
            is_frozen_and_network_isolated: true,
            mutated_bpf_loader_state: self.mutate_bpf_loader,
            quarantine_receipt_ref: WINDOW_REF.to_owned(),
        })
    }
}

pub(super) struct SpyRevocationPort {
    pub(super) broadcasts: u64,
    pub(super) propagation_ms: u64,
}

impl RevocationBroadcastPort for SpyRevocationPort {
    fn broadcast_revocation(
        &mut self,
        plan: &molten_service_fsm_core::auto_containment::ContainmentActionPlan,
    ) -> Result<RevocationBroadcastReceipt, String> {
        self.broadcasts = self.broadcasts.saturating_add(1);
        Ok(RevocationBroadcastReceipt {
            plan_ref: plan.plan_ref.clone(),
            revoked_lease_count: plan.revoke_lease_refs.len() as u64,
            revoked_session_count: plan.revoke_session_refs.len() as u64,
            fenced_stream_count: plan.fence_stream_refs.len() as u64,
            retracted_assertion_count: plan.retract_assertion_refs.len() as u64,
            observed_propagation_ms: self.propagation_ms,
            revocation_receipt_ref: AUTH_REF.to_owned(),
        })
    }
}

#[derive(Default)]
pub(super) struct SpyForensicStore {
    pub(super) pinned_capsules: Vec<ReplayCompleteForensicCapsule>,
}

impl ForensicCapsuleStorePort for SpyForensicStore {
    fn persist_and_pin_capsule(
        &mut self,
        capsule: &ReplayCompleteForensicCapsule,
    ) -> Result<ForensicRetentionHoldReceipt, String> {
        self.pinned_capsules.push(capsule.clone());
        Ok(ForensicRetentionHoldReceipt {
            capsule_ref: capsule.capsule_ref.clone(),
            retention_hold_ref: POLICY_REF.to_owned(),
            is_pinned: true,
        })
    }
}

pub(super) fn sample_policy() -> molten_service_fsm_core::auto_containment::AdmittedAutoContainmentPolicy {
    let pins = molten_service_fsm_core::auto_containment::PROTECTED_RESCUE_ALLOWLIST
        .iter()
        .map(|entry| molten_service_fsm_core::auto_containment::PinnedRescueBinaryDigest {
            rescue_id: entry.rescue_id.to_owned(),
            immutable_store_path: format!(
                "/nix/store/0123456789abcdef0123456789abcdef-{}{}",
                entry.rescue_id, entry.required_store_binary_suffix
            ),
            binary_digest_ref: RESCUE_DIGEST.to_owned(),
        })
        .collect::<Vec<_>>();
    assert!(!pins.is_empty());
    assert_eq!(pins.len(), molten_service_fsm_core::auto_containment::PROTECTED_RESCUE_ALLOWLIST.len());
    molten_service_fsm_core::auto_containment::validate_auto_containment_policy_update(
        &molten_service_fsm_core::auto_containment::AutoContainmentPolicyUpdate {
            policy_ref: POLICY_REF.to_owned(),
            policy_authority_ref: AUTH_REF.to_owned(),
            is_enabled: true,
            is_override_builtin_rescue_requested: false,
            requested_allowlist_removals: Vec::new(),
            pinned_rescue_digests: pins,
            allow_mantle_store_prefix: true,
            revocation_slo_ms: 100,
        },
    )
    .expect("policy admits")
}

pub(super) fn valid_authority() -> molten_service_fsm_core::auto_containment::ContainmentAuthorityGrant {
    molten_service_fsm_core::auto_containment::ContainmentAuthorityGrant {
        authority_ref: AUTH_REF.to_owned(),
        is_explicit_containment_authority: true,
        forbids_bpf_loader_mutation: true,
        granted_at_tick: 10,
        expires_at_tick: 500,
    }
}

pub(super) fn spoofed_worker_observation() -> molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
    molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
        window_ref: WINDOW_REF.to_owned(),
        window_status: molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::Complete,
        observed_at_tick: 150,
        unit_name: "app-worker.service".to_owned(),
        cgroup_path: "system.slice/app-worker.service".to_owned(),
        spoofable_comm: "onixos-rescue-iroh".to_owned(), // Spoofed comm!
        executable_path: "/tmp/onixos-rescue-iroh".to_owned(), // Mutable spoofed path!
        expected_binary_digest_ref: Some(APP_DIGEST.to_owned()),
        observed_binary_digest_ref: Some(TAMPERED_DIGEST.to_owned()),
        is_anomaly_flagged: true,
        active_lease_refs: vec!["lease-1".to_owned()],
        active_session_refs: Vec::new(),
        active_stream_refs: Vec::new(),
        active_assertion_refs: Vec::new(),
    }
}
