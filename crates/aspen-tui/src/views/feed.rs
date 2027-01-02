//! Live read-only `dataspace watch <pattern>` view over `molten/observe/1`.
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]

/// Maximum buffered dataspace observation events retained for display.
pub const MAX_WATCH_EVENTS: usize = 256;

/// Truthful connection/authorization status of a read-only `molten/observe/1` stream.
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum StreamStatus {
    Connected,
    Revoked(String),
    Evicted(String),
    Disconnected(String),
}

impl StreamStatus {
    #[must_use]
    pub fn from_stream_error(error: &molten_node_host::observability::ObserveStreamError) -> Self {
        match error {
            molten_node_host::observability::ObserveStreamError::GrantRevoked { .. }
            | molten_node_host::observability::ObserveStreamError::GrantGenerationStale { .. }
            | molten_node_host::observability::ObserveStreamError::GrantExpired { .. }
            | molten_node_host::observability::ObserveStreamError::MissingGrant
            | molten_node_host::observability::ObserveStreamError::UnauthorizedScope { .. } => {
                Self::Revoked(error.to_string())
            }
            molten_node_host::observability::ObserveStreamError::SlowWatcherEvicted { .. } => {
                Self::Evicted(error.to_string())
            }
            molten_node_host::observability::ObserveStreamError::StreamTerminated
            | molten_node_host::observability::ObserveStreamError::UnknownSubscriber(_) => {
                Self::Disconnected(error.to_string())
            }
        }
    }

    fn summary(&self) -> (&'static str, &str, crate::canvas::CellStyle) {
        match self {
            Self::Connected => ("CONNECTED", "live stream active", crate::canvas::CellStyle::OK),
            Self::Revoked(detail) => ("REVOKED", detail.as_str(), crate::canvas::CellStyle::ALERT),
            Self::Evicted(detail) => ("EVICTED", detail.as_str(), crate::canvas::CellStyle::WARN),
            Self::Disconnected(detail) => ("DISCONNECTED", detail.as_str(), crate::canvas::CellStyle::MUTED),
        }
    }
}

/// Read-only `dataspace watch <pattern>` terminal view.
#[derive(Clone, Debug)]
pub struct DataspaceWatchView {
    pattern: String,
    status: StreamStatus,
    events: std::collections::VecDeque<molten_node_host::observability::ObserveFrame>,
    scroll_index: usize,
}

impl DataspaceWatchView {
    #[must_use]
    pub fn new(pattern: impl Into<String>) -> Self {
        Self {
            pattern: pattern.into(),
            status: StreamStatus::Connected,
            events: std::collections::VecDeque::new(),
            scroll_index: 0,
        }
    }

    #[must_use]
    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    #[must_use]
    pub const fn status(&self) -> &StreamStatus {
        &self.status
    }

    /// Record a delivered observation frame into the bounded ring.
    pub fn ingest_frame(&mut self, frame: molten_node_host::observability::ObserveFrame) {
        if self.events.len() >= MAX_WATCH_EVENTS {
            let _ = self.events.pop_front();
        }
        self.status = StreamStatus::Connected;
        self.events.push_back(frame);
    }

    /// Transition stream state fail-closed when the `molten/observe/1` hub terminates or revokes.
    pub fn apply_stream_error(&mut self, error: &molten_node_host::observability::ObserveStreamError) {
        self.status = StreamStatus::from_stream_error(error);
    }

    pub fn scroll_down(&mut self) {
        let max_scroll_index = self.events.len().saturating_sub(1);
        self.scroll_index = self.scroll_index.saturating_add(1).min(max_scroll_index);
    }

    pub fn scroll_up(&mut self) {
        self.scroll_index = self.scroll_index.saturating_sub(1);
    }

    #[must_use]
    pub fn event_count(&self) -> u32 {
        self.events.iter().fold(0_u32, |acc, _| acc.saturating_add(1))
    }

    /// Deterministically render the `dataspace watch` view into `buf`.
    pub fn render(&self, buf: &mut crate::canvas::ScreenBuffer) {
        debug_assert!(buf.width() > 0 && buf.height() > 0);
        buf.clear();
        buf.write_header_bar(
            0,
            &format!("ASPEN DATASPACE WATCH ({}) | {}", self.pattern, crate::READ_ONLY_DIAGNOSTIC_BANNER),
        );
        let (tag, detail, style) = self.status.summary();
        buf.write_str(
            crate::canvas::CellPos { col: 1, row: 1 },
            &format!("Status: [{tag}] {detail} | Events: {}", self.events.len()),
            style,
        );
        buf.write_divider(2);
        buf.write_str(
            crate::canvas::CellPos { col: 1, row: 3 },
            "SEQ    TIME_MS   FACT",
            crate::canvas::CellStyle::MUTED,
        );

        let mut row = 4_u16;
        for frame in self.events.iter().skip(self.scroll_index) {
            if row >= buf.height() {
                break;
            }
            let line = format!("{:<6} {:<9} {}", frame.sequence, frame.recorded_at_ms, frame.payload);
            buf.write_str(crate::canvas::CellPos { col: 1, row }, &line, crate::canvas::CellStyle::PLAIN);
            row = row.saturating_add(1);
        }
        debug_assert!(row >= 4);
    }
}
