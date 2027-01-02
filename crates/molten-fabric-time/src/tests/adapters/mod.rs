mod capacity;
#[path = "harness.rs"]
mod driver;
mod fencing;
mod retention;
#[path = "receiver.rs"]
mod sink;

use preserves::ValueImpl;

use self::driver::*;
use self::sink::*;
use super::*;

const SINGLE_SLOT: u64 = 1;
const TWO_SLOTS: u64 = 2;
const RESUME_PRIORITY: i32 = 7;
const WAKE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Clone, Copy)]
struct SlotBounds {
    active_slots: u64,
    ready_slots: u64,
}

#[derive(Clone, Copy)]
struct ExpectedUsage {
    active: u64,
    ready: u64,
}

fn profile(kind: TimeProfileKind, overload: SchedulerOverloadPolicy, slots: SlotBounds) -> Profile {
    let mut requested = descriptor(kind, DescriptorId {
        id: "scheduler-adapter-regression",
        profile_ref: HASH_A,
    });
    requested.max_runnables = slots.active_slots;
    requested.max_scheduler_concurrency = SINGLE_SLOT;
    requested.max_scheduler_queue_depth = slots.ready_slots;
    requested.scheduler_policy.overload = overload;
    admit_profile(&requested).expect("bounded scheduler profile")
}

fn key(id: &str, occurrence_sequence: u64) -> RunnableKey {
    RunnableKey {
        service_id: "test-service".to_string(),
        generation: GENERATION,
        runnable_id: id.to_string(),
        occurrence_sequence,
    }
}

fn context(profile: &AdmittedTimeProfile, generation: u64) -> ExtensionClockContext {
    ExtensionClockContext::from_test_snapshot("test-service", generation, profile, Vec::new())
}

fn event_action(event: &Event) -> String {
    let fields = event.value.collect_simple_record("fabric-time-event-v2", None).expect("canonical scheduler event");
    fields
        .iter()
        .find_map(|value| {
            let field = value.collect_simple_record("field", Some(2))?;
            (field[0].as_string().as_deref() == Some("action"))
                .then(|| field[1].as_string().expect("action").into_owned())
        })
        .expect("event action")
}

type Snapshot = (SchedulerState, molten_core::fabric_time::capacity::UseState);
#[derive(Debug)]
struct DeliveryBoundary {
    snapshot: Snapshot,
    token: SchedulerWakeToken,
    sequence: u64,
}

#[octet::sealed_enum]
enum ConcreteEffects {
    Live(ThreadSchedulerWakeAdapter),
    Simulation(SimulationSchedulerWakeAdapter),
}
struct Effects {
    concrete: ConcreteEffects,
    live_receiver: Option<std::sync::mpsc::SyncSender<ReceiverInput>>,
    simulation_boundaries: std::collections::VecDeque<DeliveryBoundary>,
    preparations: u64,
    deliveries: u64,
}
#[octet::sealed_enum]
enum Prepared {
    Live((std::thread::Thread, SchedulerWakeToken)),
    Simulation(SchedulerWakeToken),
}
impl SchedulerWakePort for Effects {
    type Prepared = Prepared;
    fn prepare(
        &mut self,
        key: &RunnableKey,
        index: usize,
    ) -> molten_transport_fabric::fabric::BoundaryResult<Prepared> {
        self.preparations += 1;
        match &mut self.concrete {
            ConcreteEffects::Live(port) => port.prepare(key, index).map(Prepared::Live),
            ConcreteEffects::Simulation(port) => port.prepare(key, index).map(Prepared::Simulation),
        }
    }
    fn deliver(
        &mut self,
        prepared: Prepared,
        committed: SchedulerWakeCommit<'_>,
    ) -> molten_transport_fabric::fabric::BoundaryResult<()> {
        let token = match &prepared {
            Prepared::Live((_, token)) | Prepared::Simulation(token) => *token,
        };
        if !committed.accepts(token) {
            return Err(molten_transport_fabric::fabric::BoundaryError::capability(
                "test delivery token does not match committed occurrence",
            ));
        }
        self.deliveries += 1;
        // Capture the actual borrowed owner fields AT delivery, before entering the
        // concrete adapter. Never read state later behind the command mutex. This
        // observation travels with that real delivery, not a predicted test result.
        let boundary = DeliveryBoundary {
            snapshot: (committed.scheduler.clone(), committed.capacity.clone()),
            token,
            sequence: self.deliveries,
        };
        assert!(self.deliveries <= self.preparations);
        assert_eq!(boundary.token, token);
        match (&mut self.concrete, prepared) {
            (ConcreteEffects::Live(port), Prepared::Live(target)) => {
                self.live_receiver
                    .as_ref()
                    .expect("live receiving mailbox")
                    .send(ReceiverInput::Delivery(Box::new(boundary)))
                    .expect("record real delivery boundary");
                port.deliver(target, committed)
            }
            (ConcreteEffects::Simulation(port), Prepared::Simulation(index)) => {
                self.simulation_boundaries.push_back(boundary);
                port.deliver(index, committed)
            }
            _ => unreachable!("prepared transport matches owning port"),
        }
    }
}

fn boundary_is_committed(boundary: &DeliveryBoundary, key: &RunnableKey) -> bool {
    let (state, capacity) = &boundary.snapshot;
    let Some(row) = boundary.token.resolve(state) else {
        return false;
    };
    let active = state
        .runnables
        .iter()
        .flatten()
        .filter(|row| matches!(row.phase, RunnablePhase::Ready | RunnablePhase::Running | RunnablePhase::Blocked))
        .count();
    let ready = state.runnables.iter().flatten().filter(|row| row.phase == RunnablePhase::Ready).count();
    assert!(ready <= active);
    assert!(boundary.sequence > 0);
    &row.key == key
        && row.phase == RunnablePhase::Ready
        && !capacity.is_released
        && capacity.profile_ref == state.profile_ref
        && capacity.generation == state.generation
        && u64::try_from(active).ok() == Some(capacity.runnable_usage)
        && u64::try_from(ready).ok() == Some(capacity.queue_usage)
}
