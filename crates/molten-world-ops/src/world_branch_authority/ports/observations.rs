#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentPolicyObservation {
    pub policy_json: String,
    pub policy_ref: String,
    pub generation: u64,
    pub current: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinearOwnershipObservation {
    pub capability_ref: String,
    pub generation: u64,
    pub source_active: bool,
    pub destination_active: bool,
    pub observation_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum LinearTransferOutcome {
    Committed(Box<molten_core::world_branch_authority::LineageRealizationObservation>),
    Denied,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ActivationOutcome {
    Activated,
    Denied,
    Unknown,
}

impl ActivationOutcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Activated => "activated",
            Self::Denied => "denied",
            Self::Unknown => "unknown",
        }
    }
}
