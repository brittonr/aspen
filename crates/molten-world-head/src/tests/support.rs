use super::*;

pub(super) const INITIAL_GENERATION: u64 = 1;
pub(super) const NEXT_GENERATION: u64 = 2;
pub(super) const SIGNATURE_THRESHOLD: u16 = 1;
pub(super) const TEST_PUBLIC_KEY_BYTE: u8 = 7;
pub(super) const SIGNATURE_TAMPER_MASK: u8 = 1;
pub(super) const EXPECTED_AUTHORITY_RECHECKS: usize = 2;
pub(super) const WORLD_HEAD_SCHEMA_COUNT: usize = 3;
pub(super) const WORLD_HEAD_SCHEMA_FIELD_COUNT: u64 = 6;
pub(super) const RECORD_LABEL_FIELD_INDEX: usize = 3;
pub(super) const SCHEMA_ID_FIELD_INDEX: usize = 4;
pub(super) const TRANSITION_RECEIPT_FIELD_COUNT: u64 = 13;
pub(super) const RECEIPT_DECISION_FIELD_INDEX: usize = 1;
pub(super) const WORLD_HEAD_SCHEMA_ARTIFACTS: [&str; WORLD_HEAD_SCHEMA_COUNT] = [
    include_str!("../../../../schemas/preserves-boundaries/molten-world-head-claim-v1.preserves"),
    include_str!("../../../../schemas/preserves-boundaries/molten-world-head-conflict-v1.preserves"),
    include_str!("../../../../schemas/preserves-boundaries/molten-world-head-transition-receipt-v1.preserves"),
];

pub(super) fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

pub(super) fn commit(label: &str) -> molten_core::world_commit::WorldCommitRef {
    molten_core::world_commit::WorldCommitRef::new(reference(label)).expect("commit ref")
}

pub(super) fn branch() -> molten_core::world_head::WorldBranchId {
    molten_core::world_head::WorldBranchId::new("main").expect("branch")
}

pub(super) fn policy_ref() -> molten_core::world_head::WorldHeadPolicyRef {
    molten_core::world_head::WorldHeadPolicyRef::new(reference("head-policy")).expect("policy ref")
}

pub(super) fn history() -> Vec<molten_core::world_head::WorldCommitHistoryNode> {
    vec![
        molten_core::world_head::WorldCommitHistoryNode {
            commit: commit("root"),
            parents: Vec::new(),
        },
        molten_core::world_head::WorldCommitHistoryNode {
            commit: commit("left"),
            parents: vec![commit("root")],
        },
        molten_core::world_head::WorldCommitHistoryNode {
            commit: commit("right"),
            parents: vec![commit("root")],
        },
    ]
}

pub(super) fn world_policy() -> molten_core::world_head::WorldHeadPolicy {
    molten_core::world_head::WorldHeadPolicy {
        policy_ref: policy_ref(),
        allowed_branch_classes: std::collections::BTreeSet::from([molten_core::world_head::WorldBranchClass::Local]),
        allowed_purposes: std::collections::BTreeSet::from([
            molten_core::world_head::WorldHeadPurpose::Create,
            molten_core::world_head::WorldHeadPurpose::Advance,
        ]),
        allowed_signer_roles: std::collections::BTreeSet::from([
            molten_core::world_head::WorldHeadSignerRole::Maintainer,
        ]),
        signature_threshold: usize::from(SIGNATURE_THRESHOLD),
        max_conflicts: molten_core::world_head::MAX_WORLD_HEAD_CONFLICTS,
        allow_recovery: false,
        require_independent_recovery_currentness: true,
    }
}

pub(super) fn create_claim() -> molten_core::world_head::WorldHeadClaim {
    molten_core::world_head::WorldHeadClaim {
        branch_id: branch(),
        branch_class: molten_core::world_head::WorldBranchClass::Local,
        expected_head: None,
        successor_head: commit("root"),
        expected_generation: 0,
        successor_generation: INITIAL_GENERATION,
        purpose: molten_core::world_head::WorldHeadPurpose::Create,
        policy_ref: policy_ref(),
        source_heads: Vec::new(),
    }
}

pub(super) fn advance_claim(successor: &str) -> molten_core::world_head::WorldHeadClaim {
    molten_core::world_head::WorldHeadClaim {
        branch_id: branch(),
        branch_class: molten_core::world_head::WorldBranchClass::Local,
        expected_head: Some(commit("root")),
        successor_head: commit(successor),
        expected_generation: INITIAL_GENERATION,
        successor_generation: NEXT_GENERATION,
        purpose: molten_core::world_head::WorldHeadPurpose::Advance,
        policy_ref: policy_ref(),
        source_heads: Vec::new(),
    }
}

pub(super) fn authentication_policy(carrier: &WorldHeadSignatureCarrier) -> artifact_auth_core::AuthenticationPolicy {
    let key_identity = artifact_auth_ed25519::public_key_identity(&carrier.public_key_bytes);
    artifact_auth_core::AuthenticationPolicy {
        schema: artifact_auth_core::POLICY_SCHEMA_V1.to_string(),
        profile_id: molten_core::world_head::WORLD_HEAD_ARTIFACT_AUTH_PROFILE.to_string(),
        threshold: SIGNATURE_THRESHOLD,
        trusted_keys: vec![artifact_auth_core::TrustedKeyObservation {
            producer_id: carrier.producer_id.clone(),
            key_id: carrier.key_id.clone(),
            key_identity,
            allowed_purposes: vec![molten_core::world_head::WORLD_HEAD_ARTIFACT_AUTH_PURPOSE.to_string()],
            generation: carrier.key_generation,
            currentness: artifact_auth_core::KeyCurrentness::Current,
            currentness_ref: artifact_ref("key-currentness", "current"),
        }],
    }
}

fn artifact_ref(profile: &str, label: &str) -> artifact_auth_core::ArtifactRef {
    artifact_auth_core::ArtifactRef {
        profile: profile.to_string(),
        algorithm: artifact_auth_core::ALGORITHM_BLAKE3.to_string(),
        digest_hex: blake3::hash(label.as_bytes()).to_hex().to_string(),
    }
}

pub(super) fn signing_adapter<'a>(
    secrets: &'a molten_node_host::node_state::Scope,
) -> LocalWorldHeadSigningAdapter<'a> {
    LocalWorldHeadSigningAdapter::new(secrets, SignerIdentity {
        profile_ref: reference("crypto-profile"),
        entropy_profile_ref: reference("entropy-profile"),
        backend_ref: reference("crypto-backend"),
        producer_id: "molten".to_string(),
        allow_generation: true,
    })
    .expect("world-head signing adapter")
}

pub(super) fn signed_request(
    signer: &mut LocalWorldHeadSigningAdapter<'_>,
    claim: molten_core::world_head::WorldHeadClaim,
) -> WorldHeadExecutionRequest {
    let (_, carrier, _) =
        sign_world_head_claim(signer, &claim, molten_core::world_head::WorldHeadSignerRole::Maintainer)
            .expect("signed world-head claim");
    let policy = authentication_policy(&carrier);
    WorldHeadExecutionRequest {
        claim,
        history: history(),
        policy: world_policy(),
        authentication_policy: policy,
        signatures: vec![carrier],
        currentness: molten_core::world_head::WorldHeadCurrentnessObservation {
            durable_generation_observed: true,
            independent_ref: None,
        },
        bounds: molten_core::world_head::WorldHeadBounds::standard(),
    }
}

pub(super) struct TestAuthority {
    pub(super) admitted: bool,
    pub(super) signer_admitted: bool,
    pub(super) stale_on_recheck: bool,
    pub(super) withdraw_signer_on_recheck: bool,
    pub(super) calls: usize,
    pub(super) signer_roles: Vec<molten_core::world_head::WorldHeadSignerRole>,
}

impl TestAuthority {
    pub(super) fn new(admitted: bool) -> Self {
        Self {
            admitted,
            signer_admitted: true,
            stale_on_recheck: false,
            withdraw_signer_on_recheck: false,
            calls: 0,
            signer_roles: Vec::new(),
        }
    }
}

impl WorldHeadSignerAuthorityPort for TestAuthority {
    fn signer_authority(
        &mut self,
        _claim: &molten_core::world_head::WorldHeadClaim,
        signer: &WorldHeadVerifiedSigner<'_>,
    ) -> std::result::Result<bool, WorldHeadPortError> {
        self.signer_roles.push(signer.role);
        // Signer authority withdrawn after planning: every evaluation past the first denies.
        let is_withdrawn = self.withdraw_signer_on_recheck && self.signer_roles.len() > 1;
        Ok(self.signer_admitted && !is_withdrawn)
    }
}

impl WorldHeadAuthorityPort for TestAuthority {
    fn observe_authority(
        &mut self,
        _branch_id: &molten_core::world_head::WorldBranchId,
        policy_ref: &molten_core::world_head::WorldHeadPolicyRef,
        expected_generation: u64,
    ) -> std::result::Result<molten_core::world_head::WorldHeadAuthorityObservation, WorldHeadPortError> {
        self.calls = self.calls.saturating_add(1);
        // A recheck that observes a concurrent generation makes the local CAS report `Stale`.
        let is_recheck = self.calls > 1;
        let observed_generation = if self.stale_on_recheck && is_recheck {
            expected_generation.saturating_add(1)
        } else {
            expected_generation
        };
        Ok(molten_core::world_head::WorldHeadAuthorityObservation {
            authority_ref: molten_core::world_head::WorldHeadAuthorityRef::new(reference("authority-observation"))
                .expect("authority ref"),
            policy_ref: policy_ref.clone(),
            admitted: self.admitted,
            observed_generation,
        })
    }
}
