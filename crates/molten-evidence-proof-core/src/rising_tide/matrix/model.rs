//! Data model for the 9-repo × 6-column Rising-Tide fleet capability matrix.

/// The 6 deterministic columns of the Rising-Tide fleet capability matrix.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "snake_case")]
#[octet::sealed_enum]
pub enum MatrixColumn {
    LoopbackUnit,
    CassetteReplay,
    DeterministicChaosControlVm,
    FreshPhysicalHost,
    CrossHostLive,
    WorldPromotion,
}

impl MatrixColumn {
    pub const ALL: [Self; 6] = [
        Self::LoopbackUnit,
        Self::CassetteReplay,
        Self::DeterministicChaosControlVm,
        Self::FreshPhysicalHost,
        Self::CrossHostLive,
        Self::WorldPromotion,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::LoopbackUnit => "loopback_unit",
            Self::CassetteReplay => "cassette_replay",
            Self::DeterministicChaosControlVm => "deterministic_chaos_control_vm",
            Self::FreshPhysicalHost => "fresh_physical_host",
            Self::CrossHostLive => "cross_host_live",
            Self::WorldPromotion => "world_promotion",
        }
    }

    pub fn from_provenance(class: crate::rising_tide::RisingTideProvenanceClass) -> Self {
        match class {
            crate::rising_tide::RisingTideProvenanceClass::LoopbackUnit => Self::LoopbackUnit,
            crate::rising_tide::RisingTideProvenanceClass::CassetteReplay => Self::CassetteReplay,
            crate::rising_tide::RisingTideProvenanceClass::DeterministicChaosControlVm => {
                Self::DeterministicChaosControlVm
            }
            crate::rising_tide::RisingTideProvenanceClass::FreshPhysicalHost => Self::FreshPhysicalHost,
            crate::rising_tide::RisingTideProvenanceClass::CrossHostLive => Self::CrossHostLive,
        }
    }
}

/// Cell state in the projected 9-repo × 6-column fleet capability matrix.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "snake_case")]
#[octet::sealed_enum]
pub enum MatrixCellState {
    Verified,
    Stale,
    NotRecorded,
    NotApplicable,
}

impl MatrixCellState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Stale => "stale",
            Self::NotRecorded => "not_recorded",
            Self::NotApplicable => "not_applicable",
        }
    }
}

/// One cell of the projected 9-repo × 6-column fleet capability matrix.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MatrixCell {
    pub state: MatrixCellState,
    pub receipt_blake3_refs: alloc::vec::Vec<alloc::string::String>,
    pub hosts: alloc::vec::Vec<alloc::string::String>,
    pub non_claims: alloc::vec::Vec<alloc::string::String>,
    pub stale_reasons: alloc::vec::Vec<alloc::string::String>,
}

/// One repository row in the projected 9-repo × 6-column fleet capability matrix.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RepoCapabilityRow {
    pub repo: alloc::string::String,
    pub expected_git_rev: Option<alloc::string::String>,
    pub cells: alloc::collections::BTreeMap<MatrixColumn, MatrixCell>,
}

/// Deterministic 9-repo × 6-column Rising-Tide fleet capability matrix.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FleetCapabilityMatrix {
    pub schema: alloc::string::String,
    pub evaluated_at_unix_secs: u64,
    pub columns: alloc::vec::Vec<MatrixColumn>,
    pub rows: alloc::vec::Vec<RepoCapabilityRow>,
    pub rejected_receipts: alloc::vec::Vec<crate::rising_tide::RejectedReceipt>,
    pub unmapped_receipt_blake3s: alloc::vec::Vec<alloc::string::String>,
}
