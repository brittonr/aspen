//! Live read-only `cluster top` view displaying node metrics, eBPF stream health, and
//! `molten/observe/1` frames.
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]

/// Maximum distinct node snapshots retained in [`ClusterTopView`].
pub const MAX_CLUSTER_NODES: usize = 128;
/// Maximum recent `cluster top` frames retained in [`ClusterTopView`].
pub const MAX_TOP_FRAMES: usize = 128;

/// Read-only `cluster top` dashboard backed by `MetricsSnapshot` and `ObserveFrame`.
#[derive(Clone, Debug)]
pub struct ClusterTopView {
    nodes: std::collections::BTreeMap<String, molten_node_host::observability::MetricsSnapshot>,
    ebpf_state: molten_node_host::observability::EbpfStreamState,
    recent_frames: std::collections::VecDeque<molten_node_host::observability::ObserveFrame>,
    status_line: String,
}

impl Default for ClusterTopView {
    fn default() -> Self {
        Self::new()
    }
}

impl ClusterTopView {
    #[must_use]
    pub fn new() -> Self {
        Self {
            nodes: std::collections::BTreeMap::new(),
            ebpf_state: molten_node_host::observability::EbpfStreamState::AwaitingInitialFrame,
            recent_frames: std::collections::VecDeque::new(),
            status_line: String::from("stream: idle"),
        }
    }

    /// Record or update one node snapshot, refusing unbounded growth past [`MAX_CLUSTER_NODES`].
    pub fn upsert_node(&mut self, snapshot: molten_node_host::observability::MetricsSnapshot) {
        if !self.nodes.contains_key(&snapshot.node_id) && self.nodes.len() >= MAX_CLUSTER_NODES {
            self.status_line = format!("node table capped at {MAX_CLUSTER_NODES} entries");
            return;
        }
        self.nodes.insert(snapshot.node_id.clone(), snapshot);
    }

    pub fn set_ebpf_state(&mut self, state: molten_node_host::observability::EbpfStreamState) {
        self.ebpf_state = state;
    }

    pub fn set_status(&mut self, status: impl Into<String>) {
        self.status_line = status.into();
    }

    /// Ingest a live `molten/observe/1` `ClusterTop` frame into the bounded ring.
    pub fn ingest_frame(&mut self, frame: molten_node_host::observability::ObserveFrame) {
        if self.recent_frames.len() >= MAX_TOP_FRAMES {
            let _ = self.recent_frames.pop_front();
        }
        self.status_line = format!("stream: active (last seq={})", frame.sequence);
        self.recent_frames.push_back(frame);
    }

    #[must_use]
    pub fn node_count(&self) -> u32 {
        self.nodes.keys().fold(0_u32, |acc, _| acc.saturating_add(1))
    }

    #[must_use]
    pub fn frame_count(&self) -> u32 {
        self.recent_frames.iter().fold(0_u32, |acc, _| acc.saturating_add(1))
    }

    /// Deterministically render the `cluster top` view into `buf`.
    pub fn render(&self, buf: &mut crate::canvas::ScreenBuffer) {
        buf.clear();
        buf.write_header_bar(0, &format!("ASPEN CLUSTER TOP | {}", crate::READ_ONLY_DIAGNOSTIC_BANNER));

        let (ebpf_label, ebpf_style) = self.ebpf_status_badge();
        buf.write_str(
            crate::canvas::CellPos { col: 1, row: 1 },
            &format!("Nodes: {} | eBPF: {ebpf_label} | {}", self.nodes.len(), self.status_line),
            ebpf_style,
        );
        buf.write_divider(2);
        buf.write_str(
            crate::canvas::CellPos { col: 1, row: 3 },
            "NODE             ROLE      TERM  COMMIT  PEERS  ACTORS  LEASES  KEK",
            crate::canvas::CellStyle::PLAIN,
        );

        let row = self.render_nodes(buf);
        self.render_recent_frames(buf, row);
    }

    fn ebpf_status_badge(&self) -> (&'static str, crate::canvas::CellStyle) {
        match self.ebpf_state {
            molten_node_host::observability::EbpfStreamState::AwaitingInitialFrame => {
                ("awaiting-initial", crate::canvas::CellStyle::MUTED)
            }
            molten_node_host::observability::EbpfStreamState::Connected { .. } => {
                ("connected", crate::canvas::CellStyle::OK)
            }
            molten_node_host::observability::EbpfStreamState::Reconnecting { .. } => {
                ("reconnecting", crate::canvas::CellStyle::WARN)
            }
            molten_node_host::observability::EbpfStreamState::Unavailable { .. } => {
                ("unavailable", crate::canvas::CellStyle::ALERT)
            }
        }
    }

    fn render_nodes(&self, buf: &mut crate::canvas::ScreenBuffer) -> u16 {
        debug_assert!(buf.height() > 0);
        let mut row = 4_u16;
        let max_node_rows = buf.height().saturating_sub(6);
        for snapshot in self.nodes.values() {
            if row >= max_node_rows {
                break;
            }
            let kek_flag = if snapshot.mandatory_kek_rotation_required {
                "ROTATE"
            } else {
                "ok"
            };
            let line = format!(
                "{:<16} {:<9} {:<5} {:<7} {}/{:<4} {:<7} {:<7} {}",
                truncate_label(&snapshot.node_id, 16),
                snapshot.raft_role.as_str(),
                snapshot.raft_term,
                snapshot.raft_commit_index,
                snapshot.peers_healthy,
                snapshot.peers_total,
                snapshot.actors_active,
                snapshot.leases_active,
                kek_flag,
            );
            let style = if snapshot.mandatory_kek_rotation_required {
                crate::canvas::CellStyle::WARN
            } else {
                crate::canvas::CellStyle::PLAIN
            };
            buf.write_str(crate::canvas::CellPos { col: 1, row }, &line, style);
            row = row.saturating_add(1);
        }
        debug_assert!(row >= 4);
        row
    }

    fn render_recent_frames(&self, buf: &mut crate::canvas::ScreenBuffer, mut row: u16) {
        if row >= buf.height().saturating_sub(2) {
            return;
        }
        debug_assert!(row < buf.height());
        buf.write_divider(row);
        row = row.saturating_add(1);
        buf.write_str(
            crate::canvas::CellPos { col: 1, row },
            "Recent observe frames:",
            crate::canvas::CellStyle::MUTED,
        );
        row = row.saturating_add(1);
        for frame in self.recent_frames.iter().rev() {
            if row >= buf.height() {
                break;
            }
            let line = format!("#{} [{}ms] {}", frame.sequence, frame.recorded_at_ms, frame.payload);
            buf.write_str(crate::canvas::CellPos { col: 1, row }, &line, crate::canvas::CellStyle::PLAIN);
            row = row.saturating_add(1);
        }
        debug_assert!(row >= 2);
    }
}

fn truncate_label(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}
