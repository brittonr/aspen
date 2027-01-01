/// Classification of one logical CPU core bank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum CpuCoreKind {
    Performance,
    Efficiency,
    Homogeneous,
}

impl CpuCoreKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Performance => "performance",
            Self::Efficiency => "efficiency",
            Self::Homogeneous => "homogeneous",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "performance" => Some(Self::Performance),
            "efficiency" => Some(Self::Efficiency),
            "homogeneous" => Some(Self::Homogeneous),
            _ => None,
        }
    }
}

/// Contiguous bank of logical CPU IDs sharing core class and cluster topology.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuCoreBank {
    pub kind: CpuCoreKind,
    pub cluster_id: Option<u32>,
    pub cpu_ids: Vec<u32>,
    pub max_freq_khz: Option<u64>,
    pub capacity: Option<u32>,
}

/// Cross-architecture host CPU topology including P-core / E-core banks and AMX detection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuTopology {
    pub architecture: String,
    pub logical_cores: u32,
    pub physical_cores: u32,
    pub model_name: String,
    pub banks: Vec<CpuCoreBank>,
    pub has_amx: bool,
}

/// Host system RAM and unified GPU/TTM memory headroom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryInventory {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub free_bytes: u64,
    pub unified_gpu_total_bytes: u64,
    pub unified_gpu_used_bytes: u64,
    pub unified_gpu_headroom_bytes: u64,
}
