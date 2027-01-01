use molten_core::coordination_delivery::*;

use super::types::*;

pub trait DeliveryCommitPort {
    fn load(&self, queue_id: &str) -> PortResult<Option<PublishedState>>;

    fn compare_and_commit(&mut self, request: &CommitRequest) -> PortResult<CommitObservation>;
}

pub trait DeliveryTimerPort {
    fn apply_timer_intents(&mut self, intents: &[DispatchTimerIntent]) -> PortResult<TimerObservation>;
}

pub trait DeliveryStatusPort {
    fn publish_status(&mut self, status: &DispatchStatus) -> PortResult<StatusObservation>;
}
