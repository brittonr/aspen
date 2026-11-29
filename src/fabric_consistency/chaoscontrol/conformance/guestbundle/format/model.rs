//! Independently supplied policy, raw inputs, and Molten mirrors of the ChaosControl
//! guest-execution bundle format at [`GUEST_PRODUCER_REVISION`].

pub const GUEST_EXPECTED_SCHEMA: &str = "molten.chaoscontrol-expected-guest-execution.v1";
pub const GUEST_RECEIPT_SCHEMA: &str = "molten.external-chaoscontrol-guest-execution.v1";
pub const GUEST_RECEIPT_RECORD_LABEL: &str = "external-chaoscontrol-guest-execution-receipt-v1";
pub const GUEST_INPUTS_RECORD_LABEL: &str = "molten-chaoscontrol-guest-inputs-v1";
pub const GUEST_MEMBER_RECORD_LABEL: &str = "molten-chaoscontrol-guest-member-v1";
/// ChaosControl `main` with the archived `add-molten-bounded-cohort` change (ChaosControl #19).
/// The mirrored bundle, trust, run and replay formats are exactly that revision's.
pub const GUEST_PRODUCER_REVISION: &str = "2fc7bb080911c0c3704cf2db8a517418a993514b";
pub const GUEST_PRODUCER_TOOL: &str = "guest-execution-bundle";
pub const BUNDLE_SCHEMA: &str = "chaoscontrol.guest-execution-bundle.v1";
pub const BUNDLE_CLAIM: &str = "bounded-guest-observations";
pub const TRUST_SCHEMA: &str = "chaoscontrol.campaign-experimental-trust.v1";
pub const EXPERIMENTAL_KEY_CLASS: &str = "disposable-experimental";
pub const SIGNATURE_NAMESPACE: &str = "chaoscontrol-guest-execution-v1";
pub const RUN_CONFIG_SCHEMA: &str = "chaoscontrol.guest-cohort-run-config.v1";
pub const FAULT_SCHEDULE_SCHEMA: &str = "chaoscontrol.guest-cohort-fault-schedule.v1";
pub const REPLAY_VERDICT_SCHEMA: &str = "chaoscontrol.guest-cohort-replay-verdict.v1";
/// Where `guest-execution-bundle export` places the guest source list inside a bundle.
pub const SOURCES_MEMBER: &str = "inputs/sources.json";
pub const MAX_GUEST_MEMBER_BYTES: u64 = 4 * 1_048_576;
pub const MAX_GUEST_ARTIFACTS: usize = 4_096;
pub const MAX_GUEST_RECEIPT_BYTES: u64 = 16 * 1_048_576;
pub const REQUIRED_ROLES: [&str; 5] = ["kernel", "initrd", "run-config", "observations", "drains"];
pub const OPTIONAL_ROLES: [&str; 5] = [
    "disk-image",
    "serial",
    "fault-schedule",
    "fault-outcomes",
    "setup-snapshot",
];
/// Roles whose bytes Molten reads, re-measures and interprets. Every other declared artifact is
/// bound by its digest in the signed bundle and is not re-measured by Molten.
pub const INTERPRETED_ROLES: [&str; 5] = [
    "run-config",
    "observations",
    "drains",
    "fault-schedule",
    "fault-outcomes",
];
pub const TRUST_NON_CLAIMS: [&str; 4] = [
    "production-trust",
    "operator-identity",
    "release-signing",
    "long-term-key-custody",
];
pub const EXECUTION_NON_CLAIMS: [&str; 4] = [
    "linearizability",
    "exactly-once-delivery",
    "physical-power-loss-durability",
    "smp-determinism",
];
pub const REPLAY_NON_CLAIMS: [&str; 4] = [
    "exact-instruction-replay",
    "whole-campaign-repeatability",
    "production-trust",
    "universal-protocol-correctness",
];
/// Molten's own non-claims for an imported guest-execution receipt. Imported KVM evidence is
/// never authority, policy, security, release or production evidence. The booted guest image is
/// not measured against the expected closure (the consumer check binds the declared sources), and
/// the policy's campaign key is not shown to come from anywhere but the campaign itself.
pub const GUEST_RECEIPT_NON_CLAIMS: [&str; 16] = [
    "authority",
    "policy",
    "resources",
    "security",
    "byzantine-tolerance",
    "production-slo",
    "production-trust",
    "operator-trust-root",
    "deployment",
    "release-eligibility",
    "universal-consensus-correctness",
    "whole-campaign-repeatability",
    "physical-power-loss-durability",
    "smp-determinism",
    "booted-guest-image-measurement",
    "independent-campaign-key-provenance",
];

/// Independently provisioned operator policy for one guest-execution bundle.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExpectedGuestExecution {
    pub schema: String,
    pub producer: GuestProducer,
    pub campaign_id: String,
    /// The disposable campaign key, `ssh-ed25519 <base64>`. The importer takes the key only from
    /// this policy, but the bundle cannot show where the operator got it: when it is copied from
    /// the campaign's own trust record, an import shows only that the bundle is self-consistent.
    pub campaign_public_key: String,
    pub claim: String,
    pub protocol: chaoscontrol_smr::observation::ProtocolProfile,
    pub workload: chaoscontrol_smr::SmrWorkloadProfile,
    pub boundary_ref: String,
    pub closure: ExpectedClosure,
    pub adapter_ref: String,
    pub launch_contract_ref: String,
    pub seed: u64,
    pub fault_schedule_ref: Option<String>,
    pub verdict: chaoscontrol_smr::SafetyVerdict,
    pub replay: ExpectedReplay,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuestProducer {
    pub revision: String,
    pub tool: String,
    /// Operator-recorded build revision of the bundle tool; the bundle itself does not bind it.
    pub tool_revision: String,
}

/// The measured Molten guest closure every declared guest source must name. This binds the
/// bundle's declared `sources.json`; the booted image is not measured against the closure.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExpectedClosure {
    pub manifest_ref: String,
    pub executable_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "class", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ExpectedReplay {
    /// An original campaign booted from its images. A struct variant, so an extra key is denied.
    NotReplayed {},
    /// A replay restored from the setup checkpoint of `original_execution_ref`.
    SnapshotBacked {
        original_execution_ref: String,
        replay_class: super::ReplayClass,
    },
}

/// Raw UTF-8 inputs, read by the shell and never interpreted there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestInputs {
    pub expected: String,
    /// The closure package's `manifest.json`, its hex `manifest.sig` and hex `signing-key.pub`.
    pub closure_manifest: String,
    pub closure_signature: String,
    pub closure_public_key: String,
    pub trust: String,
    pub trust_signature: String,
    pub bundle: String,
    pub bundle_signature: String,
    pub sources: String,
    /// Interpreted artifacts keyed by role; see [`INTERPRETED_ROLES`].
    pub members: std::collections::BTreeMap<String, String>,
    pub replay_verdict: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ImportedGuest {
    pub receipt_ref: String,
    pub value: preserves::IOValue,
    pub status: String,
    pub verdict: chaoscontrol_smr::SafetyVerdict,
    pub replay_class: String,
    pub execution_ref: String,
}

/// Mirror of ChaosControl `RetainedArtifact`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetainedArtifact {
    pub role: String,
    pub name: String,
    pub digest: String,
    pub bytes: u64,
    pub location: String,
}

/// Mirror of ChaosControl `ExperimentalTrust`; field order is identity-bearing.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExperimentalTrust {
    pub schema: String,
    pub campaign_id: String,
    pub key_class: String,
    pub public_key: String,
    pub signature_namespace: String,
    pub sources_ref: String,
    pub non_claims: Vec<String>,
}

/// Mirror of ChaosControl `GuestExecutionBundle`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuestExecutionBundle {
    pub schema: String,
    pub evidence_class: chaoscontrol_smr::observation::guest::EvidenceClass,
    pub claim: String,
    pub profile_ref: String,
    pub workload_profile_ref: String,
    pub boundary_ref: String,
    pub sources_ref: String,
    pub execution_ref: String,
    pub cohort_ref: String,
    pub oracle_ref: String,
    pub history_ref: String,
    pub verdict: chaoscontrol_smr::SafetyVerdict,
    pub trust_ref: String,
    pub artifacts: Vec<RetainedArtifact>,
    pub non_claims: Vec<String>,
}
