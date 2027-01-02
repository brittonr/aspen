//! Multi-view TUI shell coordinating `ClusterTopView`, `DataspaceWatchView`,
//! `ActorInspectView`, and interactive `TraceDebugView`.
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]

/// Active screen displayed by [`TerminalApp`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ActiveView {
    ClusterTop,
    DataspaceWatch,
    ActorInspect,
    TraceDebug,
}

/// Top-level deterministic read-only TUI application state.
#[derive(Clone, Debug)]
pub struct TerminalApp {
    active_view: ActiveView,
    pub cluster_top: crate::views::vitals::ClusterTopView,
    pub dataspace_watch: crate::views::feed::DataspaceWatchView,
    pub actor_inspect: crate::views::entity::ActorInspectView,
    pub trace_debug: Option<crate::views::timetravel::TraceDebugView>,
    is_quit_requested: bool,
}

impl Default for TerminalApp {
    fn default() -> Self {
        Self::new()
    }
}

impl TerminalApp {
    #[must_use]
    pub fn new() -> Self {
        Self {
            active_view: ActiveView::ClusterTop,
            cluster_top: crate::views::vitals::ClusterTopView::new(),
            dataspace_watch: crate::views::feed::DataspaceWatchView::new("*"),
            actor_inspect: crate::views::entity::ActorInspectView::new("actor:unselected"),
            trace_debug: None,
            is_quit_requested: false,
        }
    }

    #[must_use]
    pub const fn active_view(&self) -> ActiveView {
        self.active_view
    }

    #[must_use]
    pub const fn is_quit_requested(&self) -> bool {
        self.is_quit_requested
    }

    pub fn select_view(&mut self, view: ActiveView) {
        self.active_view = view;
    }

    pub fn attach_trace_debugger(&mut self, debugger: crate::views::timetravel::TraceDebugView) {
        self.trace_debug = Some(debugger);
        self.active_view = ActiveView::TraceDebug;
    }

    /// Route one `crossterm` `KeyEvent` deterministically across views.
    pub fn handle_key_event(&mut self, event: crossterm::event::KeyEvent) {
        if self.handle_global_key(event.code) {
            return;
        }
        match self.active_view {
            ActiveView::ClusterTop | ActiveView::ActorInspect => {}
            ActiveView::DataspaceWatch => self.handle_watch_key(event.code),
            ActiveView::TraceDebug => {
                if let Some(cmd) = crate::views::timetravel::map_debug_key_event(event) {
                    if matches!(cmd, crate::views::timetravel::DebugCommand::Quit) {
                        self.is_quit_requested = true;
                    } else if let Some(debugger) = &mut self.trace_debug {
                        let _ = debugger.apply_command(cmd);
                    }
                }
            }
        }
    }

    fn handle_global_key(&mut self, code: crossterm::event::KeyCode) -> bool {
        match code {
            crossterm::event::KeyCode::Char('1') => {
                self.active_view = ActiveView::ClusterTop;
                true
            }
            crossterm::event::KeyCode::Char('2') => {
                self.active_view = ActiveView::DataspaceWatch;
                true
            }
            crossterm::event::KeyCode::Char('3') => {
                self.active_view = ActiveView::ActorInspect;
                true
            }
            crossterm::event::KeyCode::Char('4') => {
                self.active_view = ActiveView::TraceDebug;
                true
            }
            crossterm::event::KeyCode::Char('q') => {
                self.is_quit_requested = true;
                true
            }
            crossterm::event::KeyCode::Backspace
            | crossterm::event::KeyCode::Enter
            | crossterm::event::KeyCode::Left
            | crossterm::event::KeyCode::Right
            | crossterm::event::KeyCode::Up
            | crossterm::event::KeyCode::Down
            | crossterm::event::KeyCode::Home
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
            | crossterm::event::KeyCode::Esc
            | crossterm::event::KeyCode::CapsLock
            | crossterm::event::KeyCode::ScrollLock
            | crossterm::event::KeyCode::NumLock
            | crossterm::event::KeyCode::PrintScreen
            | crossterm::event::KeyCode::Pause
            | crossterm::event::KeyCode::Menu
            | crossterm::event::KeyCode::KeypadBegin
            | crossterm::event::KeyCode::Media(_)
            | crossterm::event::KeyCode::Modifier(_) => false,
        }
    }

    fn handle_watch_key(&mut self, code: crossterm::event::KeyCode) {
        match code {
            crossterm::event::KeyCode::Down | crossterm::event::KeyCode::Char('j') => {
                self.dataspace_watch.scroll_down();
            }
            crossterm::event::KeyCode::Up | crossterm::event::KeyCode::Char('k') => {
                self.dataspace_watch.scroll_up();
            }
            crossterm::event::KeyCode::Backspace
            | crossterm::event::KeyCode::Enter
            | crossterm::event::KeyCode::Left
            | crossterm::event::KeyCode::Right
            | crossterm::event::KeyCode::Home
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
            | crossterm::event::KeyCode::Esc
            | crossterm::event::KeyCode::CapsLock
            | crossterm::event::KeyCode::ScrollLock
            | crossterm::event::KeyCode::NumLock
            | crossterm::event::KeyCode::PrintScreen
            | crossterm::event::KeyCode::Pause
            | crossterm::event::KeyCode::Menu
            | crossterm::event::KeyCode::KeypadBegin
            | crossterm::event::KeyCode::Media(_)
            | crossterm::event::KeyCode::Modifier(_) => {}
        }
    }

    /// Render the currently selected view deterministically into `buf`.
    pub fn render(&self, buf: &mut crate::canvas::ScreenBuffer) {
        match self.active_view {
            ActiveView::ClusterTop => self.cluster_top.render(buf),
            ActiveView::DataspaceWatch => self.dataspace_watch.render(buf),
            ActiveView::ActorInspect => self.actor_inspect.render(buf),
            ActiveView::TraceDebug => match &self.trace_debug {
                Some(debugger) => debugger.render(buf),
                None => {
                    buf.clear();
                    buf.write_header_bar(0, "ASPEN TRACE DEBUG | NO CAPSULE ATTACHED");
                    buf.write_str(
                        crate::canvas::CellPos { col: 1, row: 2 },
                        "Open a ReplayComplete capsule via `aspen trace debug <capsule>`.",
                        crate::canvas::CellStyle::WARN,
                    );
                }
            },
        }
    }
}
