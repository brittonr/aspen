use super::*;
use crate::fabric_time::CryptographicEntropySource;

mod jitter;

const ELECTION_STREAM_ID: &str = "raft-election";
const ELECTION_PURPOSE: &str = "raft-election-timeout";
const FIRST_TIMER_SEQUENCE: u64 = 0;
const NEXT_TIMER_SEQUENCE: u64 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokioReplicaConfig {
    pub profile: crate::fabric_time::AdmittedTimeProfile,
    pub generation: u64,
    pub service_id: String,
    pub capability_ref: String,
    pub entropy_binding_ref: String,
    pub tick_duration: std::time::Duration,
    pub heartbeat_ticks: u64,
    pub election_min_ticks: u64,
    pub election_max_ticks: u64,
}

pub struct TokioReplicaPort<S: CryptographicEntropySource> {
    profile: crate::fabric_time::AdmittedTimeProfile,
    generation: u64,
    service_id: String,
    tick_duration: std::time::Duration,
    heartbeat_ticks: u64,
    election_min_ticks: u64,
    election_max_ticks: u64,
    entropy_binding_ref: String,
    entropy: crate::fabric_time::ProductionEntropyAdapter<S>,
    entropy_stream: crate::fabric_time::EntropyStreamState,
    sender: tokio::sync::mpsc::Sender<ReplicaEvent>,
    next_timer_sequence: u64,
    election_handle: Option<tokio::task::JoinHandle<()>>,
    heartbeat_handle: Option<tokio::task::JoinHandle<()>>,
    /// The last randomized election delay and the replica it was drawn for.
    drawn_delay: Option<jitter::DrawnDelay>,
}

impl<S: CryptographicEntropySource> TokioReplicaPort<S> {
    pub fn new(
        config: TokioReplicaConfig,
        source: S,
        sender: tokio::sync::mpsc::Sender<ReplicaEvent>,
    ) -> crate::failures::Result<Self> {
        validate_configuration(&config)?;
        let entropy_stream = crate::fabric_time::open_entropy_stream(
            &config.profile,
            config.generation,
            &crate::fabric_time::EntropyStreamRequest {
                profile_ref: config.profile.profile_ref.clone(),
                stream_id: ELECTION_STREAM_ID.to_string(),
                purpose: ELECTION_PURPOSE.to_string(),
                capability_ref: config.capability_ref,
                generation: config.generation,
                mode: crate::fabric_time::EntropyMode::ProductionCryptographic,
                explicit_simulation_seed: None,
                explicit_simulation_seed_ref: None,
            },
        )
        .map_err(|error| {
            crate::failures::Failure::invalid_harness(format!("live Raft entropy stream denied: {error:?}"))
        })?;
        debug_assert!(!config.service_id.is_empty());
        debug_assert!(!config.tick_duration.is_zero());
        Ok(Self {
            profile: config.profile,
            generation: config.generation,
            service_id: config.service_id,
            tick_duration: config.tick_duration,
            heartbeat_ticks: config.heartbeat_ticks,
            election_min_ticks: config.election_min_ticks,
            election_max_ticks: config.election_max_ticks,
            entropy_binding_ref: config.entropy_binding_ref,
            entropy: crate::fabric_time::ProductionEntropyAdapter::new(source),
            entropy_stream,
            sender,
            next_timer_sequence: FIRST_TIMER_SEQUENCE,
            election_handle: None,
            heartbeat_handle: None,
            drawn_delay: None,
        })
    }

    pub fn timer_profile_ref(&self) -> &str {
        &self.profile.profile_ref
    }

    pub fn entropy_binding_ref(&self) -> &str {
        &self.entropy_binding_ref
    }

    pub const fn service_generation(&self) -> u64 {
        self.generation
    }

    pub fn cancel_all(&mut self) {
        abort(&mut self.election_handle);
        abort(&mut self.heartbeat_handle);
    }

    fn timer_evidence(&mut self, input: ScheduleSpec) -> crate::failures::Result<String> {
        let timer = crate::fabric_time::schedule_timer(
            &self.profile,
            molten_core::fabric_time::TimerScheduleContext {
                active_generation: self.generation,
                active_timer_slots: 0,
            },
            &crate::fabric_time::TimerScheduleRequest {
                profile_ref: self.profile.profile_ref.clone(),
                key: crate::fabric_time::TimerKey {
                    service_id: self.service_id.clone(),
                    generation: self.generation,
                    sequence: self.next_timer_sequence,
                },
                domain: crate::fabric_time::TimeDomain::Monotonic,
                deadline_ticks: input.wait_ticks,
                kind: crate::fabric_time::TimerKind::OneShot,
                ordering_key: input.ordering_key,
                coalescing: crate::fabric_time::TimerCoalescingPolicy::CoalesceLatest,
                lateness: crate::fabric_time::TimerLatenessPolicy::DeliverRegardless,
                overload: crate::fabric_time::TimerOverloadPolicy::RejectAndRetain,
                resource_charge: crate::fabric_time::TimerResourceCharge::single_slot(),
            },
        )
        .map_err(|error| {
            crate::failures::Failure::invalid_harness(format!("live Raft timer plan denied: {error:?}"))
        })?;
        self.next_timer_sequence = self
            .next_timer_sequence
            .checked_add(NEXT_TIMER_SEQUENCE)
            .ok_or_else(|| crate::failures::Failure::invalid_harness("live Raft timer sequence overflow"))?;
        debug_assert!(self.next_timer_sequence > timer.key.sequence);
        debug_assert!(!self.profile.profile_ref.is_empty());
        crate::codec::canonical_hash(&crate::codec::record("raft-timer-plan-v1", vec![
            crate::codec::string(&self.profile.profile_ref),
            crate::codec::string(&timer.key.service_id),
            crate::codec::u64_value(timer.key.generation),
            crate::codec::u64_value(timer.key.sequence),
            crate::codec::u64_value(timer.next_deadline_ticks),
            crate::codec::u64_value(timer.ordering_key),
        ]))
    }

    fn duration(&self, ticks: u64) -> crate::failures::Result<std::time::Duration> {
        let multiplier = u32::try_from(ticks)
            .map_err(|_| crate::failures::Failure::invalid_harness("live Raft timer ticks exceed u32"))?;
        self.tick_duration
            .checked_mul(multiplier)
            .ok_or_else(|| crate::failures::Failure::invalid_harness("live Raft timer duration overflow"))
    }
}

impl TokioReplicaPort<crate::fabric_time::OperatingSystemEntropySource> {
    pub fn new_operating_system(
        config: TokioReplicaConfig,
        sender: tokio::sync::mpsc::Sender<ReplicaEvent>,
    ) -> crate::failures::Result<Self> {
        Self::new(config, crate::fabric_time::OperatingSystemEntropySource, sender)
    }
}

// A replica arms election timers only while it follows or campaigns and heartbeat timers only while
// it leads, so arming one kind cancels the other: a superseded role's timer must not fire.
// r[impl molten.consensus.raft_timer_lifecycle_safety]
impl<S: CryptographicEntropySource> ReplicaTimeEffects for TokioReplicaPort<S> {
    fn arm_election_timer(&mut self, timer_ref: &str, arm: ElectionArm) -> crate::failures::Result<String> {
        crate::codec::validate_content_ref(timer_ref)?;
        let (delay_ticks, entropy_evidence_ref) = self.election_delay_for(arm)?;
        let timer_evidence_ref = self.timer_evidence(ScheduleSpec {
            wait_ticks: delay_ticks,
            ordering_key: self.next_timer_sequence,
        })?;
        let duration = self.duration(delay_ticks)?;
        abort(&mut self.heartbeat_handle);
        abort(&mut self.election_handle);
        let sender = self.sender.clone();
        let event_timer_ref = timer_ref.to_string();
        self.election_handle = Some(tokio::spawn(async move {
            tokio::time::sleep(duration).await;
            let _closed_event = sender
                .send(ReplicaEvent::ElectionTimeout {
                    timer_ref: event_timer_ref,
                })
                .await
                .err();
        }));
        debug_assert!(self.heartbeat_handle.is_none());
        debug_assert!(self.election_handle.is_some());
        combined_timer_ref(ArmEvidence {
            kind: "election",
            plan_ref: &timer_evidence_ref,
            protocol_ref: Some(timer_ref),
            entropy_binding_ref: &self.entropy_binding_ref,
            entropy_evidence_ref: Some(&entropy_evidence_ref),
        })
    }

    fn arm_heartbeat_timer(&mut self) -> crate::failures::Result<String> {
        let timer_evidence_ref = self.timer_evidence(ScheduleSpec {
            wait_ticks: self.heartbeat_ticks,
            ordering_key: self.next_timer_sequence,
        })?;
        let duration = self.duration(self.heartbeat_ticks)?;
        abort(&mut self.election_handle);
        abort(&mut self.heartbeat_handle);
        let sender = self.sender.clone();
        self.heartbeat_handle = Some(tokio::spawn(async move {
            tokio::time::sleep(duration).await;
            let _closed_event = sender.send(ReplicaEvent::HeartbeatTimeout).await.err();
        }));
        debug_assert!(self.election_handle.is_none());
        debug_assert!(self.heartbeat_handle.is_some());
        combined_timer_ref(ArmEvidence {
            kind: "heartbeat",
            plan_ref: &timer_evidence_ref,
            protocol_ref: None,
            entropy_binding_ref: &self.entropy_binding_ref,
            entropy_evidence_ref: None,
        })
    }
}

impl<S: CryptographicEntropySource> Drop for TokioReplicaPort<S> {
    fn drop(&mut self) {
        self.cancel_all();
    }
}

fn validate_configuration(config: &TokioReplicaConfig) -> crate::failures::Result<()> {
    if config.profile.kind != crate::fabric_time::TimeProfileKind::Live {
        return Err(crate::failures::Failure::invalid_harness("Tokio Raft time port requires a live time profile"));
    }
    crate::codec::validate_content_ref(&config.entropy_binding_ref)?;
    if config.generation == 0 || config.service_id.is_empty() || config.tick_duration.is_zero() {
        return Err(crate::failures::Failure::invalid_harness(
            "Tokio Raft time port requires generation, service id, and positive tick duration",
        ));
    }
    if config.heartbeat_ticks == 0
        || config.election_min_ticks <= config.heartbeat_ticks
        || config.election_max_ticks < config.election_min_ticks
    {
        return Err(crate::failures::Failure::invalid_harness(
            "Tokio Raft time bounds require heartbeat < election minimum <= election maximum",
        ));
    }
    if config.election_max_ticks > config.profile.max_span_ticks {
        return Err(crate::failures::Failure::invalid_harness(
            "Tokio Raft election bound exceeds the admitted time profile",
        ));
    }
    debug_assert!(config.heartbeat_ticks < config.election_min_ticks);
    debug_assert!(config.election_min_ticks <= config.election_max_ticks);
    Ok(())
}

fn abort(handle: &mut Option<tokio::task::JoinHandle<()>>) {
    if let Some(handle) = handle.take() {
        handle.abort();
    }
}

struct ScheduleSpec {
    wait_ticks: u64,
    ordering_key: u64,
}

struct ArmEvidence<'a> {
    kind: &'a str,
    plan_ref: &'a str,
    protocol_ref: Option<&'a str>,
    entropy_binding_ref: &'a str,
    entropy_evidence_ref: Option<&'a str>,
}

fn combined_timer_ref(evidence: ArmEvidence<'_>) -> crate::failures::Result<String> {
    let protocol_timer = optional_ref(evidence.protocol_ref);
    let entropy_evidence = optional_ref(evidence.entropy_evidence_ref);
    crate::codec::canonical_hash(&crate::codec::record("raft-timer-arm-v1", vec![
        crate::codec::string(evidence.kind),
        crate::codec::string(evidence.plan_ref),
        protocol_timer,
        crate::codec::string(evidence.entropy_binding_ref),
        entropy_evidence,
    ]))
}

fn optional_ref(reference: Option<&str>) -> preserves::IOValue {
    reference.map_or_else(
        || crate::codec::record("none", Vec::new()),
        |value| crate::codec::record("some", vec![crate::codec::string(value)]),
    )
}
