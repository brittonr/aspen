use molten_core::world_state_oracle::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalCaseRequest {
    pub case: ExternalCaseKind,
    pub database_id: String,
    pub branch: Option<String>,
    pub rows: Vec<SemanticLedgerRow>,
    pub mutation_order: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalPortError {
    pub code: &'static str,
    pub detail: String,
    pub outcome_unknown: bool,
}

impl ExternalPortError {
    pub fn known(code: &'static str, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
            outcome_unknown: false,
        }
    }

    pub fn unknown(code: &'static str, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
            outcome_unknown: true,
        }
    }
}

pub type ExternalPortResult<T> = std::result::Result<T, ExternalPortError>;

// r[impl molten.world_state_oracle.boundary]
pub trait SemanticStateOracle {
    fn execute_case(&mut self, request: &ExternalCaseRequest) -> ExternalPortResult<ExternalSighting>;
}
