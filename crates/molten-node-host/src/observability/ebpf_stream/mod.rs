//! Continuous bounded capability-rooted Linux eBPF host-observation stream.
//!
//! Consumes ongoing bounded eBPF collector windows alongside startup reads without blocking node
//! serving, crashing the daemon, or fabricating metrics. Collector disconnect, frame truncation,
//! malformed input, or collector restart transitions stream state explicitly to `Unavailable` /
//! `Reconnecting` with gap watermarks.
// r[impl molten.linux_ebpf_observability.continuous_bounded_stream]

/// Maximum retained projections in one bounded [`LinuxHostObservationStream`].
pub const MAX_EBPF_RETAINED_PROJECTIONS: usize = 1_024;
/// Maximum retained gap watermarks in one bounded [`LinuxHostObservationStream`].
pub const MAX_EBPF_GAP_WATERMARKS: usize = 1_024;

/// Explicit reason recorded on a stream unavailability transition or gap watermark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EbpfStreamGapReason {
    CollectorDisconnected,
    FrameTruncated,
    FrameMalformed,
    ProjectionRejected(molten_core::fabric_observability::EbpfIssue),
    IncompleteAccounting,
    CollectorRestarted {
        previous_generation: u64,
        new_generation: u64,
    },
}

/// Truthful operational state of [`LinuxHostObservationStream`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EbpfStreamState {
    AwaitingInitialFrame,
    Connected { generation: u64 },
    Unavailable { reason: EbpfStreamGapReason },
    Reconnecting { attempt: u64, reason: EbpfStreamGapReason },
}

/// Bounded gap watermark recording loss, truncation, disconnect, or collector restart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EbpfGapWatermark {
    pub gap_sequence: u64,
    pub reason: EbpfStreamGapReason,
    pub at_tick: u64,
    pub previous_generation: Option<u64>,
    pub dropped_frames: u64,
}

/// Next input frame delivered from the bounded Linux eBPF collector transport.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EbpfFrameInput {
    Window {
        window: Box<molten_core::fabric_observability::EbpfWindow>,
        context: molten_core::fabric_observability::ObservationContext,
        now_tick: u64,
    },
    TruncatedFrame {
        at_tick: u64,
    },
    MalformedFrame {
        at_tick: u64,
    },
    CollectorDisconnected {
        at_tick: u64,
    },
    CollectorReconnecting {
        at_tick: u64,
    },
}

/// Outcome returned by [`LinuxHostObservationStream::ingest`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EbpfIngestOutcome {
    Projected {
        state: EbpfStreamState,
        sample_count: u64,
        complete: bool,
        gap_recorded: Option<EbpfGapWatermark>,
    },
    Transitioned {
        state: EbpfStreamState,
        gap: EbpfGapWatermark,
    },
}

/// Continuous bounded Linux eBPF host-observation stream consumer.
// r[impl molten.linux_ebpf_observability.continuous_bounded_stream]
#[derive(Debug, Clone)]
pub struct LinuxHostObservationStream {
    observation_profile: molten_core::fabric_observability::ObservationProfile,
    ebpf_profile: molten_core::fabric_observability::EbpfProfile,
    max_projections: usize,
    max_gaps: usize,
    state: EbpfStreamState,
    last_generation: Option<u64>,
    reconnect_attempts: u64,
    next_gap_sequence: u64,
    ingested_projections: u64,
    evicted_projections: u64,
    projections: std::collections::VecDeque<molten_core::fabric_observability::EbpfProjection>,
    gaps: std::collections::VecDeque<EbpfGapWatermark>,
}

impl LinuxHostObservationStream {
    /// Construct a bounded continuous host-observation stream bound to an independently selected
    /// `observation_profile` and `ebpf_profile`.
    #[must_use]
    pub fn new(
        observation_profile: molten_core::fabric_observability::ObservationProfile,
        ebpf_profile: molten_core::fabric_observability::EbpfProfile,
        max_projections: u64,
        max_gaps: u64,
    ) -> Self {
        let bounded_projections = usize::try_from(max_projections)
            .unwrap_or(MAX_EBPF_RETAINED_PROJECTIONS)
            .clamp(1, MAX_EBPF_RETAINED_PROJECTIONS);
        let bounded_gaps =
            usize::try_from(max_gaps).unwrap_or(MAX_EBPF_GAP_WATERMARKS).clamp(1, MAX_EBPF_GAP_WATERMARKS);
        Self {
            observation_profile,
            ebpf_profile,
            max_projections: bounded_projections,
            max_gaps: bounded_gaps,
            state: EbpfStreamState::AwaitingInitialFrame,
            last_generation: None,
            reconnect_attempts: 0,
            next_gap_sequence: 1,
            ingested_projections: 0,
            evicted_projections: 0,
            projections: std::collections::VecDeque::with_capacity(bounded_projections.min(64)),
            gaps: std::collections::VecDeque::with_capacity(bounded_gaps.min(64)),
        }
    }

    /// Consume one bounded eBPF frame without blocking node serving or fabricating metrics.
    pub fn ingest(&mut self, frame: EbpfFrameInput) -> EbpfIngestOutcome {
        match frame {
            EbpfFrameInput::CollectorDisconnected { at_tick } => {
                self.record_unavailability(EbpfStreamGapReason::CollectorDisconnected, at_tick)
            }
            EbpfFrameInput::TruncatedFrame { at_tick } => {
                self.record_unavailability(EbpfStreamGapReason::FrameTruncated, at_tick)
            }
            EbpfFrameInput::MalformedFrame { at_tick } => {
                self.record_unavailability(EbpfStreamGapReason::FrameMalformed, at_tick)
            }
            EbpfFrameInput::CollectorReconnecting { at_tick } => {
                self.reconnect_attempts = self.reconnect_attempts.saturating_add(1);
                let reason = match self.state {
                    EbpfStreamState::Unavailable { reason } | EbpfStreamState::Reconnecting { reason, .. } => reason,
                    EbpfStreamState::AwaitingInitialFrame | EbpfStreamState::Connected { .. } => {
                        EbpfStreamGapReason::CollectorDisconnected
                    }
                };
                let gap = self.push_gap(reason, at_tick, 0);
                self.state = EbpfStreamState::Reconnecting {
                    attempt: self.reconnect_attempts,
                    reason,
                };
                EbpfIngestOutcome::Transitioned { state: self.state, gap }
            }
            EbpfFrameInput::Window {
                window,
                context,
                now_tick,
            } => self.ingest_window(&window, &context, now_tick),
        }
    }

    #[must_use]
    pub const fn state(&self) -> EbpfStreamState {
        self.state
    }

    #[must_use]
    pub fn latest_projection(&self) -> Option<&molten_core::fabric_observability::EbpfProjection> {
        self.projections.back()
    }

    #[must_use]
    pub fn gap_watermarks(&self) -> Vec<EbpfGapWatermark> {
        self.gaps.iter().copied().collect()
    }

    #[must_use]
    pub const fn ingested_projections(&self) -> u64 {
        self.ingested_projections
    }

    #[must_use]
    pub const fn evicted_projections(&self) -> u64 {
        self.evicted_projections
    }

    #[must_use]
    pub const fn current_generation(&self) -> Option<u64> {
        self.last_generation
    }

    fn ingest_window(
        &mut self,
        window: &molten_core::fabric_observability::EbpfWindow,
        context: &molten_core::fabric_observability::ObservationContext,
        now_tick: u64,
    ) -> EbpfIngestOutcome {
        let projection = match molten_core::fabric_observability::project_ebpf_window(
            &self.observation_profile,
            &self.ebpf_profile,
            window,
            context,
            now_tick,
        ) {
            Ok(projection) => projection,
            Err(issue) => {
                return self.record_unavailability(EbpfStreamGapReason::ProjectionRejected(issue), now_tick);
            }
        };

        let Ok(sample_count) = u64::try_from(projection.samples.len()) else {
            return self.record_unavailability(EbpfStreamGapReason::FrameMalformed, now_tick);
        };

        let mut gap_recorded = None;
        if let Some(previous_generation) = self.last_generation
            && window.generation != previous_generation
        {
            gap_recorded = Some(self.push_gap(
                EbpfStreamGapReason::CollectorRestarted {
                    previous_generation,
                    new_generation: window.generation,
                },
                now_tick,
                0,
            ));
        }
        self.last_generation = Some(window.generation);
        self.reconnect_attempts = 0;

        let is_complete =
            projection.complete && projection.health.state == molten_core::fabric_observability::HealthState::Healthy;
        if !is_complete {
            let dropped = window
                .accounting
                .as_ref()
                .map_or(1, |acc| acc.producer_dropped.saturating_add(acc.consumer_dropped).saturating_add(acc.pending));
            gap_recorded = Some(self.push_gap(EbpfStreamGapReason::IncompleteAccounting, now_tick, dropped));
            self.state = EbpfStreamState::Unavailable {
                reason: EbpfStreamGapReason::IncompleteAccounting,
            };
        } else {
            self.state = EbpfStreamState::Connected {
                generation: window.generation,
            };
        }

        while self.projections.len() >= self.max_projections {
            let _ = self.projections.pop_front();
            self.evicted_projections = self.evicted_projections.saturating_add(1);
        }
        self.projections.push_back(projection);
        self.ingested_projections = self.ingested_projections.saturating_add(1);

        EbpfIngestOutcome::Projected {
            state: self.state,
            sample_count,
            complete: is_complete,
            gap_recorded,
        }
    }

    fn record_unavailability(&mut self, reason: EbpfStreamGapReason, at_tick: u64) -> EbpfIngestOutcome {
        let gap = self.push_gap(reason, at_tick, 1);
        self.state = EbpfStreamState::Unavailable { reason };
        EbpfIngestOutcome::Transitioned { state: self.state, gap }
    }

    fn push_gap(&mut self, reason: EbpfStreamGapReason, at_tick: u64, dropped_frames: u64) -> EbpfGapWatermark {
        let gap = EbpfGapWatermark {
            gap_sequence: self.next_gap_sequence,
            reason,
            at_tick,
            previous_generation: self.last_generation,
            dropped_frames,
        };
        self.next_gap_sequence = self.next_gap_sequence.saturating_add(1);
        while self.gaps.len() >= self.max_gaps {
            let _ = self.gaps.pop_front();
        }
        self.gaps.push_back(gap);
        gap
    }
}
