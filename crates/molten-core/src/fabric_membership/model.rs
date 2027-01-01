#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod kinds {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum MembershipNonClaim {
        NoConsensus,
        NoGlobalTruth,
        NoFailureProof,
        NoCapabilityAuthority,
        NoPlacementCommit,
        NoConnectivityEligibility,
        NoServiceCorrectness,
    }

    impl MembershipNonClaim {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::NoConsensus => "does-not-prove-consensus",
                Self::NoGlobalTruth => "does-not-provide-global-membership-truth",
                Self::NoFailureProof => "does-not-prove-process-failure",
                Self::NoCapabilityAuthority => "does-not-grant-capability-authority",
                Self::NoPlacementCommit => "does-not-commit-placement",
                Self::NoConnectivityEligibility => "connectivity-does-not-imply-eligibility",
                Self::NoServiceCorrectness => "does-not-prove-service-correctness",
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum FailureNonClaim {
        NoProcessDeathProof,
        NoMembershipMutation,
        NoAuthorityRevocation,
        NoOwnershipTransfer,
    }

    impl FailureNonClaim {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::NoProcessDeathProof => "does-not-prove-process-death",
                Self::NoMembershipMutation => "does-not-mutate-membership",
                Self::NoAuthorityRevocation => "does-not-revoke-authority",
                Self::NoOwnershipTransfer => "does-not-transfer-ownership",
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum MembershipProviderKind {
        Static,
        PolicyManaged,
        ConsistencyBacked,
        DeterministicSimulation,
    }

    impl MembershipProviderKind {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::Static => "static",
                Self::PolicyManaged => "policy-managed",
                Self::ConsistencyBacked => "consistency-backed",
                Self::DeterministicSimulation => "deterministic-simulation",
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum MembershipAuthorityStrength {
        ObservationOnly,
        OperatorDeclared,
        ConsistencyOrdered,
        ExternallyEnforced,
    }

    impl MembershipAuthorityStrength {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::ObservationOnly => "observation-only",
                Self::OperatorDeclared => "operator-declared",
                Self::ConsistencyOrdered => "consistency-ordered",
                Self::ExternallyEnforced => "externally-enforced",
            }
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembershipSourceProfile {
    pub schema: String,
    pub profile_id: String,
    pub profile_ref: String,
    pub provider_kind: MembershipProviderKind,
    pub authority_strength: MembershipAuthorityStrength,
    pub authority_scope: String,
    pub max_view_age_ticks: u64,
    pub non_claims: Vec<MembershipNonClaim>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum LabelAuthority {
    Advisory,
    Measured,
    OperatorDeclared,
    Authoritative,
}

impl LabelAuthority {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Advisory => "advisory",
            Self::Measured => "measured",
            Self::OperatorDeclared => "operator-declared",
            Self::Authoritative => "authoritative",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeLabel {
    pub key: String,
    pub value: String,
    pub authority: LabelAuthority,
    pub evidence_ref: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ResourceAmount {
    pub cpu_millis: u64,
    pub memory_bytes: u64,
    pub storage_bytes: u64,
}

impl ResourceAmount {
    pub const fn fits(self, requested: Self) -> bool {
        self.cpu_millis >= requested.cpu_millis
            && self.memory_bytes >= requested.memory_bytes
            && self.storage_bytes >= requested.storage_bytes
    }

    pub fn checked_sub(self, requested: Self) -> Option<Self> {
        Some(Self {
            cpu_millis: self.cpu_millis.checked_sub(requested.cpu_millis)?,
            memory_bytes: self.memory_bytes.checked_sub(requested.memory_bytes)?,
            storage_bytes: self.storage_bytes.checked_sub(requested.storage_bytes)?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeDescriptor {
    pub schema: String,
    pub node_id: String,
    pub descriptor_ref: String,
    pub compatibility_ref: String,
    pub labels: Vec<NodeLabel>,
    pub runtime_features: Vec<String>,
    pub capacity: ResourceAmount,
}

impl NodeDescriptor {
    pub fn label(&self, key: &str) -> Option<&NodeLabel> {
        self.labels.iter().find(|label| label.key == key)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembershipMember {
    pub node_id: String,
    pub descriptor_ref: String,
    pub eligibility_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembershipView {
    pub schema: String,
    pub view_id: String,
    pub epoch: u64,
    pub source_profile_ref: String,
    pub source_evidence_ref: String,
    pub authority_ref: String,
    pub eligibility_policy_ref: String,
    pub observed_at_ticks: u64,
    pub valid_until_ticks: u64,
    pub members: Vec<MembershipMember>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedMembershipView {
    pub profile: MembershipSourceProfile,
    pub view: MembershipView,
    pub descriptors: alloc::collections::BTreeMap<String, NodeDescriptor>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MembershipIssue {
    SchemaMismatch(&'static str),
    EmptyField(&'static str),
    MalformedToken(&'static str),
    MalformedRef(&'static str),
    CollectionLimitExceeded(&'static str),
    MissingNonClaim(&'static str),
    ZeroEpoch,
    ZeroFreshnessWindow,
    ObservationFromFuture,
    FreshnessWindowInvalid,
    StaleView,
    SourceProfileMismatch,
    SourceAuthorityOverclaim,
    MembersNotStrictlyOrdered,
    LabelsNotStrictlyOrdered(String),
    FeaturesNotStrictlyOrdered(String),
    DuplicateValue(&'static str),
    DescriptorMissing(String),
    DescriptorIdentityMismatch(String),
    DescriptorRefMismatch(String),
    CompatibilityMismatch(String),
    UnknownObservationSubject(String),
    DetectorProfileMissing(String),
    DetectorProfileMismatch(String),
    ObservationStale(String),
    ConfidenceOutOfRange,
    ReservationUnknownNode(String),
    ReservationExceedsCapacity(String),
    CurrentAssignmentUnknownNode(String),
    ReplicaLimitExceeded,
    SearchLimitExceeded,
    ArithmeticOverflow(&'static str),
    ProviderParityMismatch(&'static str),
}

pub use kinds::*;
