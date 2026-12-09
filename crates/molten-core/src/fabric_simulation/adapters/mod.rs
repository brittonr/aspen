#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod disk;
mod wire;

pub use disk::*;
pub use wire::*;

use super::*;

pub const MAX_PENDING_TRANSMISSIONS: usize = 1_024;
pub const MAX_ACTIVE_PARTITIONS: usize = 64;
pub const MAX_SUBMITTED_OPERATIONS: usize = 1_024;
pub const NEVER_HEALS_TICK: u64 = u64::MAX;

const DELIVERED_SUFFIX: &str = "message-delivery";
const COMPLETION_SUFFIX: &str = "storage-completion";

// r[impl molten.fabric_simulation.stateful_storage]
// r[impl molten.fabric_simulation.stateful_transport]
pub fn simulation_fault_phase(kind: SimulationFaultKind) -> crate::world_faults::FaultPhase {
    match kind {
        SimulationFaultKind::Delay | SimulationFaultKind::Pause | SimulationFaultKind::ClockSkew => {
            crate::world_faults::FaultPhase::AfterPossibleSubmit
        }
        SimulationFaultKind::Drop
        | SimulationFaultKind::Duplicate
        | SimulationFaultKind::Reorder
        | SimulationFaultKind::Partition
        | SimulationFaultKind::ClockJump => crate::world_faults::FaultPhase::BeforeResponse,
        SimulationFaultKind::Reset | SimulationFaultKind::BoundedCorruption => {
            crate::world_faults::FaultPhase::AfterDurableWrite
        }
        SimulationFaultKind::CapacityExhaustion
        | SimulationFaultKind::AuthorityRevocation
        | SimulationFaultKind::MembershipChange
        | SimulationFaultKind::PlacementReplacement
        | SimulationFaultKind::ConsistencyQuorumLoss => crate::world_faults::FaultPhase::BeforeSubmit,
        SimulationFaultKind::Crash | SimulationFaultKind::Restart => crate::world_faults::FaultPhase::ProcessRestart,
    }
}

// r[impl molten.fabric_simulation.stateful_storage]
pub fn recovery_class_for_operation(operation: &SimulatedStorageOperation) -> crate::world_faults::RecoveryClass {
    crate::world_faults::expected_recovery_for_phase(operation.phase)
}
