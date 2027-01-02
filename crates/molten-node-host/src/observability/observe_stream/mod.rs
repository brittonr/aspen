//! Authenticated read-only `molten/observe/1` subscription hub with delivery-boundary grant
//! fencing and bounded slow-watcher eviction.
//!
//! Every queued frame release verifies grant currentness and revocation atomically IMMEDIATELY
//! before dequeuing/sending so revoking a grant with observations already buffered emits zero
//! subsequently authorized releases and terminates the stream fail-closed.
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]

/// Canonical ALPN protocol identifier for live read-only Aspen observation streams.
pub const OBSERVE_PROTOCOL_ALPN: &str = "molten/observe/1";
/// Required scope for live `cluster top` observation streams.
pub const SCOPE_CLUSTER_TOP: &str = "observe:cluster-top";
/// Required scope for live `dataspace watch <pattern>` observation streams.
pub const SCOPE_DATASPACE_WATCH: &str = "observe:dataspace-watch";
/// Required scope for live `actor inspect <id>` observation streams.
pub const SCOPE_ACTOR_INSPECT: &str = "observe:actor-inspect";
/// Hard upper bound on queued frames per watcher before eviction.
pub const MAX_WATCHER_QUEUE_FRAMES: usize = 512;

/// Read-only live observation channel kind served over `molten/observe/1`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ObserveStreamKind {
    ClusterTop,
    DataspaceWatch { pattern: String },
    ActorInspect { actor_id: String },
}

impl ObserveStreamKind {
    #[must_use]
    pub const fn required_scope(&self) -> &'static str {
        match self {
            Self::ClusterTop => SCOPE_CLUSTER_TOP,
            Self::DataspaceWatch { .. } => SCOPE_DATASPACE_WATCH,
            Self::ActorInspect { .. } => SCOPE_ACTOR_INSPECT,
        }
    }
}

/// One read-only observation frame buffered for delivery over `molten/observe/1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObserveFrame {
    pub sequence: u64,
    pub kind: ObserveStreamKind,
    pub payload: String,
    pub recorded_at_ms: u64,
}

#[derive(Debug)]
struct SubscriberSlot {
    subscriber_id: u64,
    kind: ObserveStreamKind,
    grant: super::ObserveGrant,
    max_frames: usize,
    queue: std::collections::VecDeque<ObserveFrame>,
    evicted: bool,
    terminated: bool,
}

/// Publish result reporting deliveries and slow-watcher evictions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishOutcome {
    pub delivered_subscribers: u64,
    pub evicted_subscriber_ids: Vec<u64>,
}

/// Timing and bounded queue options for opening an observation subscription.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObserveSubscribeOptions {
    pub now_ms: u64,
    pub max_frames: u64,
}

/// Request identifying the subscriber and evaluation timestamp for dequeuing one buffered frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameReleaseInput {
    pub subscriber_id: u64,
    pub now_ms: u64,
}

/// Bounded authenticated `molten/observe/1` stream hub enforcing per-scope admission, slow-watcher
/// eviction, and delivery-boundary grant fencing on every frame release.
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]
#[derive(Debug)]
pub struct ObserveStreamHub {
    fence: super::ObserveGrantFence,
    next_subscriber_id: u64,
    next_frame_sequence: u64,
    subscribers: std::collections::BTreeMap<u64, SubscriberSlot>,
}

impl ObserveStreamHub {
    #[must_use]
    pub fn new(fence: super::ObserveGrantFence) -> Self {
        Self {
            fence,
            next_subscriber_id: 1,
            next_frame_sequence: 1,
            subscribers: std::collections::BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn fence(&self) -> &super::ObserveGrantFence {
        &self.fence
    }

    /// Authenticate and open a bounded read-only observation subscription.
    ///
    /// # Errors
    /// Returns [`ObserveStreamError`] fail-closed if the grant is missing, revoked, stale,
    /// expired, or lacks the exact scope required by `kind`.
    pub fn subscribe(
        &mut self,
        kind: ObserveStreamKind,
        grant: Option<&super::ObserveGrant>,
        options: ObserveSubscribeOptions,
    ) -> Result<u64, super::ObserveStreamError> {
        let grant = grant.ok_or(super::ObserveStreamError::MissingGrant)?;
        let _gen = self.fence.verify_grant(grant, kind.required_scope(), options.now_ms)?;
        let subscriber_id = self.next_subscriber_id;
        self.next_subscriber_id = self.next_subscriber_id.saturating_add(1);
        let bounded_frames = usize::try_from(options.max_frames)
            .unwrap_or(MAX_WATCHER_QUEUE_FRAMES)
            .clamp(1, MAX_WATCHER_QUEUE_FRAMES);
        self.subscribers.insert(subscriber_id, SubscriberSlot {
            subscriber_id,
            kind,
            grant: grant.clone(),
            max_frames: bounded_frames,
            queue: std::collections::VecDeque::with_capacity(bounded_frames.min(32)),
            evicted: false,
            terminated: false,
        });
        Ok(subscriber_id)
    }

    /// Publish an observation frame to all matching active subscribers, cleanly evicting any slow
    /// subscriber whose bounded queue would overflow.
    pub fn publish(
        &mut self,
        kind: &ObserveStreamKind,
        payload: impl Into<String>,
        recorded_at_ms: u64,
    ) -> PublishOutcome {
        let sequence = self.next_frame_sequence;
        self.next_frame_sequence = self.next_frame_sequence.saturating_add(1);
        let frame = ObserveFrame {
            sequence,
            kind: kind.clone(),
            payload: payload.into(),
            recorded_at_ms,
        };
        let mut delivered = 0_u64;
        let mut evicted_ids = Vec::with_capacity(self.subscribers.len());
        for slot in self.subscribers.values_mut() {
            if slot.terminated || slot.evicted || &slot.kind != kind {
                continue;
            }
            if slot.queue.len() >= slot.max_frames {
                slot.queue.clear();
                slot.evicted = true;
                slot.terminated = true;
                evicted_ids.push(slot.subscriber_id);
                continue;
            }
            slot.queue.push_back(frame.clone());
            delivered = delivered.saturating_add(1);
        }
        debug_assert!(self.next_frame_sequence > sequence);
        debug_assert!(evicted_ids.len() <= self.subscribers.len());
        PublishOutcome {
            delivered_subscribers: delivered,
            evicted_subscriber_ids: evicted_ids,
        }
    }

    /// Release the next queued frame for `subscriber_id`, atomically re-verifying the subscriber's
    /// grant against [`ObserveGrantFence`] IMMEDIATELY before dequeuing any buffered frame.
    ///
    /// # Errors
    /// Returns [`ObserveStreamError`] on revocation, stale generation, expiry, slow-watcher
    /// eviction, or unknown/terminated subscriber.
    pub fn release_next_frame(
        &mut self,
        input: FrameReleaseInput,
    ) -> Result<Option<ObserveFrame>, super::ObserveStreamError> {
        let FrameReleaseInput { subscriber_id, now_ms } = input;
        let slot = self
            .subscribers
            .get_mut(&subscriber_id)
            .ok_or(super::ObserveStreamError::UnknownSubscriber(subscriber_id))?;
        if slot.evicted {
            return Err(super::ObserveStreamError::SlowWatcherEvicted {
                subscriber_id,
                max_frames: slot.max_frames,
            });
        }
        if slot.terminated {
            return Err(super::ObserveStreamError::StreamTerminated);
        }
        if let Err(error) = self.fence.verify_grant(&slot.grant, slot.kind.required_scope(), now_ms) {
            slot.queue.clear();
            slot.terminated = true;
            return Err(error);
        }
        debug_assert!(!slot.evicted && !slot.terminated);
        debug_assert_eq!(slot.subscriber_id, subscriber_id);
        Ok(slot.queue.pop_front())
    }

    #[must_use]
    pub fn queued_len(&self, subscriber_id: u64) -> u64 {
        self.subscribers.get(&subscriber_id).map_or(0, |slot| slot.queue.len() as u64)
    }
}
