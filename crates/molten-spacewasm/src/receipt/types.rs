#[derive(Clone, Debug)]
pub struct Resource {
    pub interpreter_bytes: u64,
    pub interpreter_peak: u64,
    pub ir_bytes: u64,
    pub ir_peak: u64,
    pub stack_bytes: u64,
    pub linear_bytes: u64,
    /// Cumulative counted work, not a segment grant or profile ceiling.
    pub instruction_bound: u64,
}

impl Resource {
    pub(super) fn value(&self) -> preserves::IOValue {
        molten_preserves_shell::record("spacewasm-resource-v1", vec![
            molten_preserves_shell::u64_value(self.interpreter_bytes),
            molten_preserves_shell::u64_value(self.interpreter_peak),
            molten_preserves_shell::u64_value(self.ir_bytes),
            molten_preserves_shell::u64_value(self.ir_peak),
            molten_preserves_shell::u64_value(self.stack_bytes),
            molten_preserves_shell::u64_value(self.linear_bytes),
            molten_preserves_shell::u64_value(self.instruction_bound),
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Terminal {
    Finished,
    Failed(crate::continuation::Failure),
}

impl Terminal {
    pub fn value(&self) -> preserves::IOValue {
        match self {
            Self::Finished => molten_preserves_shell::record("finished", Vec::new()),
            Self::Failed(failure) => molten_preserves_shell::record("failed", vec![failure.value()]),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Output {
    Absent,
    Canonical(Vec<u8>),
    Rejected { bytes: Vec<u8>, issue: String },
}

impl Output {
    pub fn bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Absent => None,
            Self::Canonical(bytes) | Self::Rejected { bytes, .. } => Some(bytes),
        }
    }

    pub fn capacity(&self) -> u64 {
        match self {
            Self::Absent => 0,
            Self::Canonical(bytes) => crate::usize_to_u64(bytes.capacity()),
            Self::Rejected { bytes, issue } => {
                crate::usize_to_u64(bytes.capacity()).saturating_add(crate::usize_to_u64(issue.capacity()))
            }
        }
    }

    pub fn value(&self) -> preserves::IOValue {
        match self {
            Self::Absent => molten_preserves_shell::record("output-absent", Vec::new()),
            Self::Canonical(bytes) => molten_preserves_shell::record("canonical-output", vec![
                molten_preserves_shell::string(molten_preserves_shell::content_ref_from_bytes(bytes)),
                molten_preserves_shell::u64_value(bytes.len() as u64),
            ]),
            Self::Rejected { bytes, issue } => molten_preserves_shell::record("rejected-output", vec![
                molten_preserves_shell::string(molten_preserves_shell::content_ref_from_bytes(bytes)),
                molten_preserves_shell::u64_value(bytes.len() as u64),
                molten_preserves_shell::string(issue),
            ]),
        }
    }
}
