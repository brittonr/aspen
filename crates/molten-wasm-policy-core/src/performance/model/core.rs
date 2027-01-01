pub const PERFORMANCE_PHASE_COUNT: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Denial {
    pub blockers: alloc::vec::Vec<alloc::string::String>,
}

impl Denial {
    pub fn new(blocker: impl Into<alloc::string::String>) -> Self {
        Self {
            blockers: alloc::vec![blocker.into()],
        }
    }

    pub fn from_blockers(blockers: impl IntoIterator<Item = alloc::string::String>) -> Self {
        let mut blockers = blockers.into_iter().collect::<alloc::vec::Vec<_>>();
        blockers.sort();
        blockers.dedup();
        Self { blockers }
    }
}

impl core::fmt::Display for Denial {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{}", self.blockers.join("; "))
    }
}

impl core::error::Error for Denial {}

pub type Result<T, E = Denial> = core::result::Result<T, E>;

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum BenchmarkLane {
    Fast,
    Deep,
}

impl BenchmarkLane {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Deep => "deep",
        }
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum Phase {
    Compilation,
    Instantiation,
    Execution,
}

impl Phase {
    pub const ALL: [Self; PERFORMANCE_PHASE_COUNT] = [Self::Compilation, Self::Instantiation, Self::Execution];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Compilation => "compilation",
            Self::Instantiation => "instantiation",
            Self::Execution => "execution",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "compilation" => Some(Self::Compilation),
            "instantiation" => Some(Self::Instantiation),
            "execution" => Some(Self::Execution),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum EvidenceRole {
    RecordedOnly,
}

impl EvidenceRole {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RecordedOnly => "recorded-only",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SightglassCohort {
    pub revision: alloc::string::String,
    pub runner: alloc::string::String,
    pub raw_schema: alloc::string::String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SamplingProfile {
    pub processes: u32,
    pub iterations_per_process: u32,
    pub min_samples_per_phase: u32,
    pub max_samples_per_phase: u32,
}

impl SamplingProfile {
    pub fn expected_samples_per_phase(&self) -> Result<u32> {
        self.processes
            .checked_mul(self.iterations_per_process)
            .ok_or_else(|| Denial::new("benchmark sampling process and iteration product overflowed"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BenchmarkSuite {
    pub lane: BenchmarkLane,
    pub suite_id: alloc::string::String,
    pub measurement: alloc::string::String,
    pub pin_to_single_core: bool,
    pub materialization_bundle_refs: alloc::vec::Vec<alloc::string::String>,
    pub workload_refs: alloc::vec::Vec<alloc::string::String>,
    pub host_class_ref: alloc::string::String,
    pub resource_envelope_ref: alloc::string::String,
    pub engine_cohort_ref: alloc::string::String,
    pub engine_artifact_ref: alloc::string::String,
    pub runner_artifact_ref: alloc::string::String,
    pub phases: alloc::vec::Vec<Phase>,
    pub sampling: SamplingProfile,
}
