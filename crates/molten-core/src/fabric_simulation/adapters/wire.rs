use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulatedTransmission {
    pub transmission_id: String,
    pub destination: String,
    pub port_id: String,
    pub request_ref: String,
    pub generation: u64,
    pub submitted_at_tick: u64,
    pub eligible_at_tick: u64,
}

impl SimulatedTransmission {
    // r[impl molten.fabric_simulation.stateful_transport]
    pub fn effective_ready_tick(&self, partitions: &[SimulatedPartition]) -> u64 {
        partitions
            .iter()
            .filter(|partition| partition.destination == self.destination)
            .map(|partition| partition.heals_at_tick)
            .fold(self.eligible_at_tick, u64::max)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulatedPartition {
    pub fault_id: String,
    pub destination: String,
    pub heals_at_tick: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportIssue {
    PendingOverflow { actual: usize, maximum: usize },
    PartitionOverflow { actual: usize, maximum: usize },
    DuplicateTransmissionId(String),
    DuplicatePartition(String),
    UnknownTransmission(String),
    UnknownPartition(String),
    NotDeliverable(String),
    Overflow(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulatedTransportState {
    pending: Vec<SimulatedTransmission>,
    dropped: Vec<SimulatedTransmission>,
    delivered: Vec<SimulatedTransmission>,
    partitions: Vec<SimulatedPartition>,
    healed: Vec<SimulatedPartition>,
}

impl Default for SimulatedTransportState {
    fn default() -> Self {
        Self::new()
    }
}

impl SimulatedTransportState {
    /// Transport state with no in-flight, dropped, delivered, or partitioned path.
    pub fn new() -> Self {
        Self {
            pending: Vec::new(),
            dropped: Vec::new(),
            delivered: Vec::new(),
            partitions: Vec::new(),
            healed: Vec::new(),
        }
    }

    pub fn submit(&mut self, transmission: SimulatedTransmission) -> Result<(), TransportIssue> {
        if self.pending.len() >= MAX_PENDING_TRANSMISSIONS {
            return Err(TransportIssue::PendingOverflow {
                actual: self.pending.len().checked_add(1).ok_or(TransportIssue::Overflow("pending"))?,
                maximum: MAX_PENDING_TRANSMISSIONS,
            });
        }
        if self.pending.iter().any(|existing| existing.transmission_id == transmission.transmission_id) {
            return Err(TransportIssue::DuplicateTransmissionId(transmission.transmission_id));
        }
        self.pending.push(transmission);
        Ok(())
    }

    // r[impl molten.fabric_simulation.stateful_transport]
    pub fn delay_transmission(&mut self, transmission_id: &str, eligible_at_tick: u64) -> Result<(), TransportIssue> {
        let transmission = self
            .pending
            .iter_mut()
            .find(|existing| existing.transmission_id == transmission_id)
            .ok_or_else(|| TransportIssue::UnknownTransmission(transmission_id.to_string()))?;
        transmission.eligible_at_tick = transmission.eligible_at_tick.max(eligible_at_tick);
        Ok(())
    }

    // r[impl molten.fabric_simulation.stateful_transport]
    pub fn drop_transmission(&mut self, transmission_id: &str) -> Result<SimulatedTransmission, TransportIssue> {
        let index = self
            .pending
            .iter()
            .position(|existing| existing.transmission_id == transmission_id)
            .ok_or_else(|| TransportIssue::UnknownTransmission(transmission_id.to_string()))?;
        let dropped = self.pending.remove(index);
        self.dropped.push(dropped.clone());
        Ok(dropped)
    }

    pub fn open_partition(&mut self, partition: SimulatedPartition) -> Result<(), TransportIssue> {
        if self.partitions.len() >= MAX_ACTIVE_PARTITIONS {
            return Err(TransportIssue::PartitionOverflow {
                actual: self.partitions.len().checked_add(1).ok_or(TransportIssue::Overflow("partitions"))?,
                maximum: MAX_ACTIVE_PARTITIONS,
            });
        }
        if self.partitions.iter().any(|existing| existing.fault_id == partition.fault_id) {
            return Err(TransportIssue::DuplicatePartition(partition.fault_id));
        }
        self.partitions.push(partition);
        Ok(())
    }

    // r[impl molten.fabric_simulation.stateful_transport]
    pub fn heal_ready_partitions(&mut self, tick: u64) {
        let mut still_blocked = Vec::with_capacity(self.partitions.len());
        for partition in self.partitions.drain(..) {
            if tick >= partition.heals_at_tick {
                self.healed.push(partition);
            } else {
                still_blocked.push(partition);
            }
        }
        self.partitions = still_blocked;
    }

    pub fn is_destination_blocked(&self, destination: &str) -> bool {
        self.partitions.iter().any(|partition| partition.destination == destination)
    }

    // r[impl molten.fabric_simulation.stateful_transport]
    pub fn eligible_deliveries(&self, tick: u64) -> Vec<EligibleChoice> {
        self.pending
            .iter()
            .filter(|transmission| {
                transmission.eligible_at_tick <= tick && !self.is_destination_blocked(&transmission.destination)
            })
            .map(|transmission| EligibleChoice {
                kind: SchedulerChoiceKind::MessageDelivery,
                choice_id: message_delivery_choice_id(&transmission.transmission_id),
                node_id: transmission.destination.clone(),
                generation: transmission.generation,
                ready_at_tick: transmission.eligible_at_tick,
            })
            .collect()
    }

    // r[impl molten.fabric_simulation.stateful_transport]
    pub fn deliver(&mut self, transmission_id: &str, tick: u64) -> Result<SimulatedTransmission, TransportIssue> {
        let index = self
            .pending
            .iter()
            .position(|existing| existing.transmission_id == transmission_id)
            .ok_or_else(|| TransportIssue::UnknownTransmission(transmission_id.to_string()))?;
        let transmission = &self.pending[index];
        if transmission.eligible_at_tick > tick || self.is_destination_blocked(&transmission.destination) {
            return Err(TransportIssue::NotDeliverable(transmission_id.to_string()));
        }
        let delivered = self.pending.remove(index);
        self.delivered.push(delivered.clone());
        Ok(delivered)
    }

    pub fn pending(&self) -> &[SimulatedTransmission] {
        &self.pending
    }

    pub fn dropped(&self) -> &[SimulatedTransmission] {
        &self.dropped
    }

    pub fn delivered(&self) -> &[SimulatedTransmission] {
        &self.delivered
    }

    pub fn partitions(&self) -> &[SimulatedPartition] {
        &self.partitions
    }

    pub fn healed(&self) -> &[SimulatedPartition] {
        &self.healed
    }

    pub fn next_readiness(&self, tick: u64) -> Option<u64> {
        self.pending
            .iter()
            .filter(|transmission| self.effective_readiness(transmission) > tick)
            .map(|transmission| self.effective_readiness(transmission))
            .min()
    }

    fn effective_readiness(&self, transmission: &SimulatedTransmission) -> u64 {
        transmission.effective_ready_tick(&self.partitions)
    }
}

pub fn message_delivery_choice_id(transmission_id: &str) -> String {
    format!("{DELIVERED_SUFFIX}-{transmission_id}")
}
