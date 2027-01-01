#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod claims;
mod closure;
mod constants;
mod limits;
mod retention;

pub use claims::*;
pub use closure::*;
pub use constants::*;
pub use limits::*;
pub use retention::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ReplicaObjectDomain {
    Commit,
    Root(crate::world_commit::RootKind),
}

impl ReplicaObjectDomain {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Commit => "world-commit",
            Self::Root(kind) => kind.as_str(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum ReplicaObjectRef {
    Commit(crate::world_commit::WorldCommitRef),
    Root(crate::world_commit::RevisionRootRef),
}

impl ReplicaObjectRef {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Commit(reference) => reference.as_str(),
            Self::Root(reference) => reference.as_str(),
        }
    }

    pub const fn domain(&self) -> ReplicaObjectDomain {
        match self {
            Self::Commit(_) => ReplicaObjectDomain::Commit,
            Self::Root(reference) => ReplicaObjectDomain::Root(reference.kind()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReplicaMeshIssue {
    InvalidBounds(&'static str),
    ObjectLimitExceeded,
    ByteLimitExceeded,
    DuplicateCommit(String),
    DuplicateRoot(String),
    MissingRequestedCommit,
    MissingParent(String),
    MissingRoot(String),
    CommitIdentityMismatch(String),
    CommitCoreInvalid(String),
    NonCanonicalCommitCore(String),
    EmptyRootObject(String),
    DagReferenceInvalid(String),
    DagPlanningDenied(String),
    InventoryObjectUnknown(String),
    ReplicationManifestDrift,
    ReplicationPlanningDenied(String),
    ReplicationObjectUnsolicited(String),
    ClaimLimitExceeded,
    ClaimEnvelopeInvalid(String),
    ClaimConflictInvalid(String),
    RetentionClassLimitExceeded,
    DuplicateRetentionClass(String),
    MissingRetentionClass(String),
    RetentionRootLimitExceeded(String),
    RetentionRootUnknown(String),
    RetentionOwnerInvalid(String),
    RemoteLeaseInvalid(String),
    RetentionBindingDenied(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaActivationFacts {
    pub closure_complete: bool,
    pub domains_verified: bool,
    pub schemas_admitted: bool,
    pub current_policy_admitted: bool,
    pub current_authority_admitted: bool,
    pub claim_admitted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaActivationDecision {
    pub admitted: bool,
    pub diagnostics: Vec<String>,
    pub non_claims: Vec<String>,
}

pub fn dag_object_to_replica(
    object: &crate::dag_sync::GraphObjectRef,
    descriptors: &[ReplicaObjectDescriptor],
) -> Option<ReplicaObjectRef> {
    descriptors
        .iter()
        .find(|descriptor| descriptor.object_ref.as_str() == object.as_str())
        .map(|descriptor| descriptor.object_ref.clone())
}
