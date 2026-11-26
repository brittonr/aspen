//! How much of a candidate bundle an export may disclose.

/// The disclosure profile of a candidate bundle export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateBundleExportProfile {
    Internal,
    Public,
    Diagnostic,
}

impl CandidateBundleExportProfile {
    pub fn parse(value: &str) -> crate::failure::Result<Self> {
        match value {
            "internal" => Ok(Self::Internal),
            "public" => Ok(Self::Public),
            "diagnostic" => Ok(Self::Diagnostic),
            _ => Err(crate::failure::KernelError::invalid_harness(format!(
                "unsupported retention bundle export profile {value}; expected internal, public, or diagnostic"
            ))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Internal => "internal",
            Self::Public => "public",
            Self::Diagnostic => "diagnostic",
        }
    }

    /// The loss classification a bundle profile record must carry.
    pub fn loss_classification(self) -> &'static str {
        match self {
            Self::Internal => "local-full-fidelity",
            Self::Public => "deny-sensitive",
            Self::Diagnostic => "diagnostic-redacted-view",
        }
    }
}
