use super::digests::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

digest_reference!(EffectRootRef);
digest_reference!(SchedulerRootRef);
digest_reference!(TimeRootRef);
digest_reference!(EntropyRootRef);
digest_reference!(RuntimeProfileRootRef);
digest_reference!(PolicyRootRef);
digest_reference!(AuthorityObservationRootRef);
digest_reference!(OpaqueMachineSnapshotRootRef);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum RevisionRootRef {
    Artifact(ArtifactRootRef),
    Schema(SchemaRootRef),
    DurableState(DurableStateRootRef),
    Tasks(TaskRootRef),
    History(HistoryRootRef),
    Effects(EffectRootRef),
    Scheduler(SchedulerRootRef),
    Time(TimeRootRef),
    Entropy(EntropyRootRef),
    RuntimeProfile(RuntimeProfileRootRef),
    Policy(PolicyRootRef),
    AuthorityObservation(AuthorityObservationRootRef),
    OpaqueMachineSnapshot(OpaqueMachineSnapshotRootRef),
}

impl RevisionRootRef {
    pub const fn kind(&self) -> RootKind {
        match self {
            Self::Artifact(_) => RootKind::Artifact,
            Self::Schema(_) => RootKind::Schema,
            Self::DurableState(_) => RootKind::DurableState,
            Self::Tasks(_) => RootKind::Tasks,
            Self::History(_) => RootKind::History,
            Self::Effects(_) => RootKind::Effects,
            Self::Scheduler(_) => RootKind::Scheduler,
            Self::Time(_) => RootKind::Time,
            Self::Entropy(_) => RootKind::Entropy,
            Self::RuntimeProfile(_) => RootKind::RuntimeProfile,
            Self::Policy(_) => RootKind::Policy,
            Self::AuthorityObservation(_) => RootKind::AuthorityObservation,
            Self::OpaqueMachineSnapshot(_) => RootKind::OpaqueMachineSnapshot,
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Artifact(reference) => reference.as_str(),
            Self::Schema(reference) => reference.as_str(),
            Self::DurableState(reference) => reference.as_str(),
            Self::Tasks(reference) => reference.as_str(),
            Self::History(reference) => reference.as_str(),
            Self::Effects(reference) => reference.as_str(),
            Self::Scheduler(reference) => reference.as_str(),
            Self::Time(reference) => reference.as_str(),
            Self::Entropy(reference) => reference.as_str(),
            Self::RuntimeProfile(reference) => reference.as_str(),
            Self::Policy(reference) => reference.as_str(),
            Self::AuthorityObservation(reference) => reference.as_str(),
            Self::OpaqueMachineSnapshot(reference) => reference.as_str(),
        }
    }

    pub fn parse(kind: RootKind, value: impl Into<String>) -> Result<Self, RevisionPointerError> {
        let value = value.into();
        let parsed = match kind {
            RootKind::Artifact => ArtifactRootRef::new(value).map(Self::Artifact),
            RootKind::Schema => SchemaRootRef::new(value).map(Self::Schema),
            RootKind::DurableState => DurableStateRootRef::new(value).map(Self::DurableState),
            RootKind::Tasks => TaskRootRef::new(value).map(Self::Tasks),
            RootKind::History => HistoryRootRef::new(value).map(Self::History),
            RootKind::Effects => EffectRootRef::new(value).map(Self::Effects),
            RootKind::Scheduler => SchedulerRootRef::new(value).map(Self::Scheduler),
            RootKind::Time => TimeRootRef::new(value).map(Self::Time),
            RootKind::Entropy => EntropyRootRef::new(value).map(Self::Entropy),
            RootKind::RuntimeProfile => RuntimeProfileRootRef::new(value).map(Self::RuntimeProfile),
            RootKind::Policy => PolicyRootRef::new(value).map(Self::Policy),
            RootKind::AuthorityObservation => AuthorityObservationRootRef::new(value).map(Self::AuthorityObservation),
            RootKind::OpaqueMachineSnapshot => {
                OpaqueMachineSnapshotRootRef::new(value).map(Self::OpaqueMachineSnapshot)
            }
        }?;
        debug_assert_eq!(parsed.kind(), kind);
        debug_assert!(!parsed.as_str().is_empty());
        Ok(parsed)
    }
}
