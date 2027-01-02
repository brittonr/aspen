//! Interactive offline time-travel debugger view backed by
//! `molten_core::fabric_observability::TimeTravelSession`.
//!
//! Refuses `CapsuleKind::DiagnosticRedacted` and evicted-watermark capsules fail-closed.
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]

mod render;

/// Interactive command accepted by [`TraceDebugView`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum DebugCommand {
    StepForward,
    StepBackward,
    JumpTo(u64),
    ToggleDiff,
    InspectState,
    Quit,
}

/// Deterministic feedback emitted after applying a [`DebugCommand`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DebugFeedback {
    Moved { cursor: u64, turn_count: u64 },
    DiffToggled { is_diff_visible: bool },
    InspectModeSelected,
    BoundaryReached(molten_core::fabric_observability::TimeTravelIssue),
    QuitRequested,
}

/// Map a `crossterm` `KeyEvent` to an interactive [`DebugCommand`].
#[must_use]
pub fn map_debug_key_event(event: crossterm::event::KeyEvent) -> Option<DebugCommand> {
    if event.modifiers.contains(crossterm::event::KeyModifiers::CONTROL)
        && matches!(event.code, crossterm::event::KeyCode::Char('c'))
    {
        return Some(DebugCommand::Quit);
    }
    debug_assert!(
        !event.modifiers.contains(crossterm::event::KeyModifiers::CONTROL)
            || !matches!(event.code, crossterm::event::KeyCode::Char('c'))
    );
    let mapped = match event.code {
        crossterm::event::KeyCode::Char('n') | crossterm::event::KeyCode::Right => Some(DebugCommand::StepForward),
        crossterm::event::KeyCode::Char('p') | crossterm::event::KeyCode::Left => Some(DebugCommand::StepBackward),
        crossterm::event::KeyCode::Char('g') | crossterm::event::KeyCode::Home => Some(DebugCommand::JumpTo(0)),
        crossterm::event::KeyCode::Char('d') => Some(DebugCommand::ToggleDiff),
        crossterm::event::KeyCode::Char('s') => Some(DebugCommand::InspectState),
        crossterm::event::KeyCode::Char('q') | crossterm::event::KeyCode::Esc => Some(DebugCommand::Quit),
        crossterm::event::KeyCode::Backspace
        | crossterm::event::KeyCode::Enter
        | crossterm::event::KeyCode::Up
        | crossterm::event::KeyCode::Down
        | crossterm::event::KeyCode::End
        | crossterm::event::KeyCode::PageUp
        | crossterm::event::KeyCode::PageDown
        | crossterm::event::KeyCode::Tab
        | crossterm::event::KeyCode::BackTab
        | crossterm::event::KeyCode::Delete
        | crossterm::event::KeyCode::Insert
        | crossterm::event::KeyCode::F(_)
        | crossterm::event::KeyCode::Char(_)
        | crossterm::event::KeyCode::Null
        | crossterm::event::KeyCode::CapsLock
        | crossterm::event::KeyCode::ScrollLock
        | crossterm::event::KeyCode::NumLock
        | crossterm::event::KeyCode::PrintScreen
        | crossterm::event::KeyCode::Pause
        | crossterm::event::KeyCode::Menu
        | crossterm::event::KeyCode::KeypadBegin
        | crossterm::event::KeyCode::Media(_)
        | crossterm::event::KeyCode::Modifier(_) => None,
    };
    debug_assert!(mapped.is_none() || !matches!(event.code, crossterm::event::KeyCode::Null));
    mapped
}

/// Interactive offline, network-disabled time-travel debugger view.
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]
#[derive(Clone, Debug)]
pub struct TraceDebugView {
    pub(crate) session: molten_core::fabric_observability::TimeTravelSession,
    pub(crate) is_diff_visible: bool,
    pub(crate) divergence: Option<molten_core::fabric_observability::TimeTravelDivergence>,
    pub(crate) status_message: String,
}

impl TraceDebugView {
    /// Open an offline exact-replay debugger over `capsule`, refusing `DiagnosticRedacted` or
    /// evicted-watermark capsules fail-closed.
    ///
    /// # Errors
    /// Returns `CapsuleIssue` diagnostics when `capsule` is redacted, evicted, or invalid.
    pub fn open(
        capsule: molten_core::fabric_observability::FlightCapsule,
    ) -> Result<Self, Vec<molten_core::fabric_observability::CapsuleIssue>> {
        let session = molten_core::fabric_observability::TimeTravelSession::open_exact_replay(capsule)?;
        Ok(Self::from_session(session))
    }

    /// Open an offline exact-replay debugger inside an explicitly empty state root with network
    /// disabled, refusing non-empty state roots and redacted/evicted capsules fail-closed.
    ///
    /// # Errors
    /// Returns `FlightRecorderError` when `empty_state_root` is missing/non-empty or `capsule`
    /// fails exact-replay validation.
    pub fn open_in_empty_root(
        capsule: molten_core::fabric_observability::FlightCapsule,
        empty_state_root: &std::path::Path,
    ) -> Result<Self, molten_node_host::observability::FlightRecorderError> {
        let session =
            molten_node_host::observability::open_offline_time_travel_in_empty_root(capsule, empty_state_root)?;
        Ok(Self::from_session(session))
    }

    fn from_session(session: molten_core::fabric_observability::TimeTravelSession) -> Self {
        let turn_count = session.turn_count();
        Self {
            session,
            is_diff_visible: true,
            divergence: None,
            status_message: format!("loaded ReplayComplete capsule ({turn_count} turns, network disabled)"),
        }
    }

    #[must_use]
    pub const fn session(&self) -> &molten_core::fabric_observability::TimeTravelSession {
        &self.session
    }

    #[must_use]
    pub const fn is_diff_visible(&self) -> bool {
        self.is_diff_visible
    }

    #[must_use]
    pub const fn divergence(&self) -> Option<&molten_core::fabric_observability::TimeTravelDivergence> {
        self.divergence.as_ref()
    }

    /// Apply one interactive [`DebugCommand`] and update deterministic status feedback.
    pub fn apply_command(&mut self, command: DebugCommand) -> DebugFeedback {
        match command {
            DebugCommand::StepForward => self.step_forward(),
            DebugCommand::StepBackward => self.step_backward(),
            DebugCommand::JumpTo(target) => self.jump_to(target),
            DebugCommand::ToggleDiff => {
                self.is_diff_visible = !self.is_diff_visible;
                self.status_message = if self.is_diff_visible {
                    String::from("state diff view enabled")
                } else {
                    String::from("state diff view hidden")
                };
                DebugFeedback::DiffToggled {
                    is_diff_visible: self.is_diff_visible,
                }
            }
            DebugCommand::InspectState => {
                self.is_diff_visible = false;
                self.status_message = format!("inspecting full state at cursor {}", self.session.cursor());
                DebugFeedback::InspectModeSelected
            }
            DebugCommand::Quit => {
                self.status_message = String::from("closing time-travel session");
                DebugFeedback::QuitRequested
            }
        }
    }

    fn step_forward(&mut self) -> DebugFeedback {
        match self.session.step_forward() {
            Ok(turn) => {
                let turn_index = turn.turn_index;
                let cursor = self.session.cursor();
                let turn_count = self.session.turn_count();
                self.status_message = format!("stepped forward to turn {turn_index} (cursor {cursor}/{turn_count})");
                DebugFeedback::Moved { cursor, turn_count }
            }
            Err(issue) => {
                self.status_message = String::from("already at end of trace");
                DebugFeedback::BoundaryReached(issue)
            }
        }
    }

    fn step_backward(&mut self) -> DebugFeedback {
        match self.session.step_backward() {
            Ok(cursor) => {
                let turn_count = self.session.turn_count();
                self.status_message = format!("stepped backward to cursor {cursor}/{turn_count}");
                DebugFeedback::Moved { cursor, turn_count }
            }
            Err(issue) => {
                self.status_message = String::from("already at start of trace");
                DebugFeedback::BoundaryReached(issue)
            }
        }
    }

    fn jump_to(&mut self, target: u64) -> DebugFeedback {
        match self.session.jump_to_turn(target) {
            Ok(cursor) => {
                let turn_count = self.session.turn_count();
                self.status_message = format!("jumped to cursor {cursor}/{turn_count}");
                DebugFeedback::Moved { cursor, turn_count }
            }
            Err(issue) => {
                self.status_message = format!("cursor {target} out of bounds (max {})", self.session.turn_count());
                DebugFeedback::BoundaryReached(issue)
            }
        }
    }

    /// Compare candidate replay outcomes against the recorded capsule and highlight exact
    /// divergence if any turn diverges.
    pub fn evaluate_divergence(
        &mut self,
        candidate_turns: &[molten_core::fabric_observability::ReplayTurnOutcome],
    ) -> Option<&molten_core::fabric_observability::TimeTravelDivergence> {
        self.divergence = self.session.first_divergence(candidate_turns);
        match &self.divergence {
            Some(div) => {
                let key_hint = div.first_diverging_key.as_deref().unwrap_or("<none>");
                self.status_message = format!(
                    "FIRST DIVERGENCE at turn {} ({}) key={key_hint}",
                    div.turn_index,
                    render::divergence_kind_label(div.kind)
                );
            }
            None => {
                self.status_message = String::from("candidate replay matched recorded capsule bit-identically");
            }
        }
        self.divergence.as_ref()
    }

    /// Compute the key-level diff produced by the turn at the current cursor.
    ///
    /// # Errors
    /// Returns `TimeTravelIssue::AtStartOfTrace` at cursor `0`.
    pub fn current_diff(
        &self,
    ) -> Result<molten_core::fabric_observability::StateDiff, molten_core::fabric_observability::TimeTravelIssue> {
        self.session.diff_current_turn()
    }
}
