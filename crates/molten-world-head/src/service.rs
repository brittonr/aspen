use super::WorldHeadAuthorityPort;
use super::WorldHeadConflictPort;
use super::WorldHeadReconciliationPort;
use super::WorldHeadSignerAuthorityPort;
use super::WorldHeadSigningPort;
use super::WorldHeadStatePort;

mod admission;
mod execute;
mod receipts;

pub use self::admission::*;
pub use self::execute::*;
pub use self::receipts::*;

const STATEMENT_SET_IDENTITY_DOMAIN: &str = "molten.world-head.statement-set.v1";
const DECISION_DENIED: &str = "denied";
const DECISION_CONFLICT: &str = "conflict";
