//! Live read-only `actor inspect <id>` view over `molten/observe/1`.
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]

/// Maximum state keys displayed in [`ActorInspectView`].
pub const MAX_INSPECT_STATE_KEYS: usize = 256;
/// Maximum recent actor observation frames retained.
pub const MAX_INSPECT_FRAMES: usize = 128;

const HEX_CHARS: [char; 16] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'a', 'b', 'c', 'd', 'e', 'f',
];

/// Read-only point-in-time snapshot of an actor's identity, causal index, and state entries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorSnapshot {
    pub actor_id: String,
    pub incarnation_id: String,
    pub generation: u64,
    pub last_turn_index: u64,
    pub last_cause_kind: String,
    pub causal_parent_ref: Option<String>,
    pub state_root: String,
    pub state_entries: std::collections::BTreeMap<String, Vec<u8>>,
}

/// Read-only `actor inspect <id>` terminal view.
#[derive(Clone, Debug)]
pub struct ActorInspectView {
    actor_id: String,
    snapshot: Option<ActorSnapshot>,
    status: crate::views::feed::StreamStatus,
    recent_frames: std::collections::VecDeque<molten_node_host::observability::ObserveFrame>,
}

impl ActorInspectView {
    #[must_use]
    pub fn new(actor_id: impl Into<String>) -> Self {
        Self {
            actor_id: actor_id.into(),
            snapshot: None,
            status: crate::views::feed::StreamStatus::Connected,
            recent_frames: std::collections::VecDeque::new(),
        }
    }

    #[must_use]
    pub fn actor_id(&self) -> &str {
        &self.actor_id
    }

    pub fn set_snapshot(&mut self, mut snapshot: ActorSnapshot) {
        if snapshot.state_entries.len() > MAX_INSPECT_STATE_KEYS {
            snapshot.state_entries = snapshot.state_entries.into_iter().take(MAX_INSPECT_STATE_KEYS).collect();
        }
        self.snapshot = Some(snapshot);
    }

    pub fn ingest_frame(&mut self, frame: molten_node_host::observability::ObserveFrame) {
        if self.recent_frames.len() >= MAX_INSPECT_FRAMES {
            let _ = self.recent_frames.pop_front();
        }
        self.status = crate::views::feed::StreamStatus::Connected;
        self.recent_frames.push_back(frame);
    }

    pub fn apply_stream_error(&mut self, error: &molten_node_host::observability::ObserveStreamError) {
        self.status = crate::views::feed::StreamStatus::from_stream_error(error);
    }

    /// Deterministically render the `actor inspect` view into `buf`.
    pub fn render(&self, buf: &mut crate::canvas::ScreenBuffer) {
        debug_assert!(buf.width() > 0 && buf.height() > 0);
        buf.clear();
        buf.write_header_bar(
            0,
            &format!("ASPEN ACTOR INSPECT ({}) | {}", self.actor_id, crate::READ_ONLY_DIAGNOSTIC_BANNER),
        );

        let mut row = 1_u16;
        match &self.snapshot {
            Some(snap) => {
                let parent = snap.causal_parent_ref.as_deref().unwrap_or("<none>");
                buf.write_str(
                    crate::canvas::CellPos { col: 1, row },
                    &format!(
                        "Incarnation: {} | Gen: {} | Turn: {} | Cause: {}",
                        snap.incarnation_id, snap.generation, snap.last_turn_index, snap.last_cause_kind
                    ),
                    crate::canvas::CellStyle::OK,
                );
                row = row.saturating_add(1);
                buf.write_str(
                    crate::canvas::CellPos { col: 1, row },
                    &format!("StateRoot: {} | CausalParent: {parent}", snap.state_root),
                    crate::canvas::CellStyle::PLAIN,
                );
                row = row.saturating_add(1);
                buf.write_divider(row);
                row = row.saturating_add(1);
                buf.write_str(
                    crate::canvas::CellPos { col: 1, row },
                    "STATE ENTRIES:",
                    crate::canvas::CellStyle::MUTED,
                );
                row = row.saturating_add(1);

                let state_end_row = buf.height().saturating_sub(5);
                for (key, value) in &snap.state_entries {
                    if row >= state_end_row {
                        break;
                    }
                    let rendered_val = format_preview_bytes(value);
                    buf.write_str(
                        crate::canvas::CellPos { col: 2, row },
                        &format!("{key} = {rendered_val}"),
                        crate::canvas::CellStyle::PLAIN,
                    );
                    row = row.saturating_add(1);
                }
            }
            None => {
                buf.write_str(
                    crate::canvas::CellPos { col: 1, row },
                    "No actor snapshot loaded yet.",
                    crate::canvas::CellStyle::WARN,
                );
                row = row.saturating_add(1);
            }
        }

        debug_assert!(row >= 1);
        if row < buf.height().saturating_sub(2) {
            self.render_stream_section(buf, row);
        }
    }

    fn render_stream_section(&self, buf: &mut crate::canvas::ScreenBuffer, mut row: u16) {
        debug_assert!(row < buf.height());
        buf.write_divider(row);
        row = row.saturating_add(1);
        let status_text = match &self.status {
            crate::views::feed::StreamStatus::Connected => "Stream: CONNECTED",
            crate::views::feed::StreamStatus::Revoked(_) => "Stream: REVOKED",
            crate::views::feed::StreamStatus::Evicted(_) => "Stream: EVICTED",
            crate::views::feed::StreamStatus::Disconnected(_) => "Stream: DISCONNECTED",
        };
        buf.write_str(crate::canvas::CellPos { col: 1, row }, status_text, crate::canvas::CellStyle::MUTED);
        row = row.saturating_add(1);
        for frame in self.recent_frames.iter().rev() {
            if row >= buf.height() {
                break;
            }
            buf.write_str(
                crate::canvas::CellPos { col: 2, row },
                &format!("#{} {}", frame.sequence, frame.payload),
                crate::canvas::CellStyle::PLAIN,
            );
            row = row.saturating_add(1);
        }
        debug_assert!(row >= 2);
    }
}

pub(crate) fn format_preview_bytes(bytes: &[u8]) -> String {
    match core::str::from_utf8(bytes) {
        Ok(text) if text.chars().all(|ch| !ch.is_control()) => {
            let clipped: String = text.chars().take(48).collect();
            format!("\"{clipped}\"")
        }
        Ok(_) | Err(_) => {
            let mut out = String::from("0x");
            for byte in bytes.iter().take(16) {
                let hi = usize::from(byte >> 4);
                let lo = usize::from(byte & 0x0f);
                out.push(HEX_CHARS[hi]);
                out.push(HEX_CHARS[lo]);
            }
            if bytes.len() > 16 {
                out.push_str("...");
            }
            out
        }
    }
}
