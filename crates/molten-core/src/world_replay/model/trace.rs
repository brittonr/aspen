use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum PlaybackProfileKind {
    Logical,
    Opaque,
}

impl PlaybackProfileKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Logical => "logical",
            Self::Opaque => "opaque",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackProfile {
    pub kind: PlaybackProfileKind,
    pub profile_ref: crate::world_commit::SnapshotProfileRef,
    pub cohort_ref: Option<crate::world_commit::SnapshotCohortRef>,
    pub snapshot_descriptor_ref: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum PlaybackTransitionInputKind {
    Command,
    Event,
    RecordedEffect,
}

impl PlaybackTransitionInputKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Event => "event",
            Self::RecordedEffect => "recorded-effect",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackTransitionInput {
    pub kind: PlaybackTransitionInputKind,
    pub input_ref: String,
    pub schema_ref: String,
    pub length_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackTransitionStep {
    pub position: u64,
    pub expected_parent: crate::world_commit::WorldCommitRef,
    pub input: PlaybackTransitionInput,
    pub profile_ref: crate::world_commit::SnapshotProfileRef,
    pub expected_successor: crate::world_commit::WorldCommitRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackTransitionTrail {
    pub schema: String,
    pub trace_ref: String,
    pub initial_commit: crate::world_commit::WorldCommitRef,
    pub profile: PlaybackProfile,
    pub steps: Vec<PlaybackTransitionStep>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackBounds {
    pub max_steps: usize,
    pub max_members: usize,
    pub max_member_bytes: u64,
    pub max_total_bytes: u64,
    pub max_field_path_segments: usize,
    pub max_field_segment_bytes: usize,
    pub max_diagnostics: usize,
}

impl Default for PlaybackBounds {
    fn default() -> Self {
        Self {
            max_steps: MAX_WORLD_REPLAY_STEPS,
            max_members: MAX_WORLD_REPLAY_MEMBERS,
            max_member_bytes: MAX_WORLD_REPLAY_MEMBER_BYTES,
            max_total_bytes: MAX_WORLD_REPLAY_TOTAL_BYTES,
            max_field_path_segments: MAX_WORLD_REPLAY_FIELD_PATH_SEGMENTS,
            max_field_segment_bytes: MAX_WORLD_REPLAY_FIELD_SEGMENT_BYTES,
            max_diagnostics: MAX_WORLD_REPLAY_DIAGNOSTICS,
        }
    }
}

pub fn playback_non_claims() -> Vec<String> {
    WORLD_REPLAY_NON_CLAIMS.iter().map(ToString::to_string).collect()
}
