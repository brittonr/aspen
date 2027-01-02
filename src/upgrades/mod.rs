//! Upgrade sessions (`molten::migrations`, alias `molten::migrations`).
//!
//! Plans, tasks, receipts, name pointers, compatibility windows and every decision over them live
//! in the `no_std` kernel `molten_catalog_upgrades_core::migrations`. This module is its shell: the
//! capability-rooted upgrade store (`shelf`), session creation, name pointers, status and rollback
//! (`lifecycle`), task execution against the store and ledger (`runner`), ledger and registry
//! walks for impact sets and cleanup admission (`walks`), and the `IOValue` facade with the strict
//! Octet source-gate port (`values`). Kernel values with a `value` field are re-exported here with
//! the `IOValue` the caller passed or received.

mod lifecycle;
mod runner;
mod shelf;
mod values;
mod walks;

#[cfg(test)]
mod tests;

pub use self::lifecycle::*;
pub use self::runner::*;
pub use self::values::*;
pub use self::walks::*;

type IoValue = preserves::IOValue;

mod kernel_types {
    use super::*;

    /// Every upgrade task kind a plan may carry.
    pub const SUPPORTED_TASK_KINDS: &[&str] = molten_catalog_upgrades_core::migrations::SUPPORTED_TASK_KINDS;

    pub type UpgradeCompatibilityWindow = molten_catalog_upgrades_core::migrations::UpgradeCompatibilityWindow;
    pub type UpgradeStatus = molten_catalog_upgrades_core::migrations::UpgradeStatus;
    pub type UpgradeTask = molten_catalog_upgrades_core::migrations::UpgradeTask;
    pub type UpgradeTaskInput = molten_catalog_upgrades_core::migrations::UpgradeTaskInput;
    pub type UpgradeTaskStatus = molten_catalog_upgrades_core::migrations::UpgradeTaskStatus;

    /// A plan input whose strict Octet source-gate receipts are `IOValue`s.
    pub type UpgradePlanInput = molten_catalog_upgrades_core::migrations::UpgradePlanInput<IoValue>;
    /// A name move request whose strict Octet source-gate receipts are `IOValue`s.
    pub type NameMovePlanInput = molten_catalog_upgrades_core::migrations::NameMovePlanInput<IoValue>;
    /// A parsed plan carrying the `IOValue` it was read from.
    pub type UpgradePlan = molten_catalog_upgrades_core::migrations::UpgradePlan<IoValue>;
    /// A parsed receipt carrying its `IOValue`.
    pub type UpgradeReceipt = molten_catalog_upgrades_core::migrations::UpgradeReceipt<IoValue>;
    /// A parsed name pointer carrying its `IOValue`.
    pub type NamePointer = molten_catalog_upgrades_core::migrations::NamePointer<IoValue>;
}
pub use self::kernel_types::*;
