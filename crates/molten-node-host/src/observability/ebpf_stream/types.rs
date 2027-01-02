//! Bounded stream state, gap watermark, retention, and frame input types for
//! [`super::LinuxObservationStream`].

/// Maximum retained projections in one bounded [`super::LinuxObservationStream`].
pub const MAX_EBPF_RETAINED_PROJECTIONS: usize = 1_024;
/// Maximum retained gap watermarks in one bounded [`super::LinuxObservationStream`].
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

/// Truthful operational state of [`super::LinuxObservationStream`].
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

/// Outcome returned by [`super::LinuxObservationStream::ingest`].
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

/// Bounded ring capacities for retained projections and gap watermarks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EbpfStreamRetention {
    pub max_projections: u64,
    pub max_gaps: u64,
}
