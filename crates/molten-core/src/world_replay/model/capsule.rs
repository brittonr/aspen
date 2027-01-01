#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum PlaybackPodMemberRole {
    Trace,
    WorldCommit,
    TypedRoot(crate::world_commit::RootKind),
    Artifact,
    Schema,
    Policy,
    RuntimeProfile,
    RuntimeCohort,
    SnapshotDescriptor,
    TransitionInput,
    ContentManifest,
    SealedReproductionBundle,
    SourceInventory,
    ObservationLedger,
    OpaqueDiagnostic,
}

impl PlaybackPodMemberRole {
    pub fn label(self) -> String {
        match self {
            Self::Trace => "trace".to_string(),
            Self::WorldCommit => "world-commit".to_string(),
            Self::TypedRoot(kind) => format!("typed-root:{}", kind.as_str()),
            Self::Artifact => "artifact".to_string(),
            Self::Schema => "schema".to_string(),
            Self::Policy => "policy".to_string(),
            Self::RuntimeProfile => "runtime-profile".to_string(),
            Self::RuntimeCohort => "runtime-cohort".to_string(),
            Self::SnapshotDescriptor => "snapshot-descriptor".to_string(),
            Self::TransitionInput => "transition-input".to_string(),
            Self::ContentManifest => "content-manifest".to_string(),
            Self::SealedReproductionBundle => "sealed-reproduction-bundle".to_string(),
            Self::SourceInventory => "source-inventory".to_string(),
            Self::ObservationLedger => "observation-ledger".to_string(),
            Self::OpaqueDiagnostic => "opaque-diagnostic".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum PlaybackMemberCodec {
    CanonicalPreservesV1,
    RawBytesV1,
    ContentManifestV1,
    SealedReproductionBundleV1,
}

impl PlaybackMemberCodec {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CanonicalPreservesV1 => "canonical-preserves-v1",
            Self::RawBytesV1 => "raw-bytes-v1",
            Self::ContentManifestV1 => "content-manifest-v1",
            Self::SealedReproductionBundleV1 => "sealed-reproduction-bundle-v1",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum PlaybackMemberProtection {
    Public,
    Ciphertext { descriptor_ref: String },
}

impl PlaybackMemberProtection {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Ciphertext { .. } => "ciphertext",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackPodMember {
    pub object_ref: String,
    pub roles: Vec<PlaybackPodMemberRole>,
    pub codec: PlaybackMemberCodec,
    pub length_bytes: u64,
    pub protection: PlaybackMemberProtection,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackPod {
    pub schema: String,
    pub capsule_ref: String,
    pub trace_ref: String,
    pub profile: super::trace::PlaybackProfile,
    pub members: Vec<PlaybackPodMember>,
    pub non_claims: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlaybackClosureRequirement {
    pub object_ref: String,
    pub role: PlaybackPodMemberRole,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackCommitClosure {
    pub commit_ref: crate::world_commit::WorldCommitRef,
    pub parents: Vec<crate::world_commit::WorldCommitRef>,
    pub roots: Vec<crate::world_commit::RevisionRootRef>,
    pub canonical_identity_verified: bool,
}
