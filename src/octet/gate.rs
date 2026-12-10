#[path = "gate/core/baseline.rs"]
mod baseline;
#[path = "gate/core/baseline_records.rs"]
mod baseline_records;
#[path = "gate/validation/closure.rs"]
mod closure;
#[path = "gate/validation/corpus.rs"]
mod corpus;
#[path = "parts/gate/p002/body.rs"]
mod evaluate;
#[path = "gate/validation/findings.rs"]
mod findings;
#[path = "parts/gate/p009/body.rs"]
mod helpers;
#[path = "gate/core/models.rs"]
mod models;
#[path = "gate/core/operations.rs"]
mod operations;
#[path = "gate/validation/receipts.rs"]
mod receipts;
#[path = "gate/core/scope.rs"]
mod scope;
#[path = "gate/validation/source_gate.rs"]
mod source_gate;
#[path = "gate/core/types.rs"]
mod types;
#[path = "gate/validation/workspace.rs"]
mod workspace;

pub use self::baseline::*;
use self::baseline_records::*;
pub use self::closure::*;
use self::corpus::*;
pub use self::evaluate::*;
use self::findings::*;
use self::helpers::*;
use self::models::*;
pub use self::operations::*;
pub use self::receipts::*;
#[cfg(test)]
pub(crate) use self::scope::manifest_override;
pub use self::scope::*;
pub use self::source_gate::*;
pub use self::types::*;
use self::workspace::*;

#[cfg(test)]
#[path = "gate/tests/mod.rs"]
mod tests;
