//! Deterministic `ScreenBuffer` rendering for [`super::TraceDebugView`].
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]

impl super::TraceDebugView {
    /// Deterministically render the offline time-travel debugger into `buf`.
    pub fn render(&self, buf: &mut crate::canvas::ScreenBuffer) {
        debug_assert!(buf.width() > 0 && buf.height() > 0);
        buf.clear();
        let net_tag = if self.session.is_network_disabled() {
            "NETWORK DISABLED"
        } else {
            "NETWORK ENABLED"
        };
        buf.write_header_bar(
            0,
            &format!("ASPEN TRACE DEBUG [{}] | capsule={}", net_tag, self.session.capsule().capsule_id),
        );

        let mut row = 1_u16;
        buf.write_str(
            crate::canvas::CellPos { col: 1, row },
            &format!(
                "Cursor: {}/{} | StateRoot: {} | Keys: [n]ext [p]rev [g]start [d]iff [s]tate [q]uit",
                self.session.cursor(),
                self.session.turn_count(),
                self.session.current_state_root(),
            ),
            crate::canvas::CellStyle::OK,
        );
        row = row.saturating_add(1);
        buf.write_str(
            crate::canvas::CellPos { col: 1, row },
            &format!("Status: {}", self.status_message),
            crate::canvas::CellStyle::MUTED,
        );
        row = row.saturating_add(1);
        buf.write_divider(row);
        row = row.saturating_add(1);

        row = self.render_turn_metadata(buf, row);
        row = self.render_state_or_diff(buf, row);
        debug_assert!(row >= 4);
        self.render_divergence_panel(buf, row);
    }

    fn render_turn_metadata(&self, buf: &mut crate::canvas::ScreenBuffer, start_row: u16) -> u16 {
        let mut row = start_row;
        if row >= buf.height() {
            return row;
        }
        debug_assert!(row < buf.height());
        match self.session.current_turn() {
            Some(turn) => {
                let inc = turn.actor_incarnation_id.as_deref().unwrap_or("<none>");
                let parent = turn.causal_parent_ref.as_deref().unwrap_or("<none>");
                buf.write_str(
                    crate::canvas::CellPos { col: 1, row },
                    &format!(
                        "Turn #{} | Actor: {} (inc={inc}) | Cause: {} | Effects: {}",
                        turn.turn_index,
                        turn.actor,
                        turn.cause_kind,
                        turn.effects.len(),
                    ),
                    crate::canvas::CellStyle::PLAIN,
                );
                row = row.saturating_add(1);
                if row < buf.height() {
                    buf.write_str(
                        crate::canvas::CellPos { col: 1, row },
                        &format!("CausalParent: {parent}"),
                        crate::canvas::CellStyle::MUTED,
                    );
                    row = row.saturating_add(1);
                }
            }
            None => {
                buf.write_str(
                    crate::canvas::CellPos { col: 1, row },
                    "Cursor 0: Initial starting snapshot (before turn 0)",
                    crate::canvas::CellStyle::MUTED,
                );
                row = row.saturating_add(1);
            }
        }
        debug_assert!(row > start_row);
        row
    }

    fn render_state_or_diff(&self, buf: &mut crate::canvas::ScreenBuffer, start_row: u16) -> u16 {
        let mut row = start_row;
        let max_row = if self.divergence.is_some() {
            buf.height().saturating_sub(5)
        } else {
            buf.height()
        };
        if row >= max_row {
            return row;
        }
        debug_assert!(row < max_row);
        buf.write_divider(row);
        row = row.saturating_add(1);

        if self.is_diff_visible
            && let Ok(diff) = self.session.diff_current_turn()
        {
            return draw_diff_entries(buf, &diff, RowRange {
                start: row,
                max: max_row,
            });
        }

        buf.write_str(crate::canvas::CellPos { col: 1, row }, "STATE SNAPSHOT:", crate::canvas::CellStyle::MUTED);
        row = row.saturating_add(1);
        for (key, value) in self.session.current_state_entries() {
            if row >= max_row {
                break;
            }
            let preview = crate::views::entity::format_preview_bytes(value);
            buf.write_str(
                crate::canvas::CellPos { col: 2, row },
                &format!("{key} = {preview}"),
                crate::canvas::CellStyle::PLAIN,
            );
            row = row.saturating_add(1);
        }
        debug_assert!(row > start_row);
        row
    }

    fn render_divergence_panel(&self, buf: &mut crate::canvas::ScreenBuffer, start_row: u16) {
        let Some(div) = &self.divergence else {
            return;
        };
        let mut row = start_row;
        if row >= buf.height() {
            return;
        }
        debug_assert!(row < buf.height());
        buf.write_divider(row);
        row = row.saturating_add(1);
        if row < buf.height() {
            buf.write_str(
                crate::canvas::CellPos { col: 1, row },
                &format!(
                    "FIRST DIVERGENCE: turn={} kind={} key={}",
                    div.turn_index,
                    divergence_kind_label(div.kind),
                    div.first_diverging_key.as_deref().unwrap_or("<none>"),
                ),
                crate::canvas::CellStyle::ALERT,
            );
            row = row.saturating_add(1);
        }
        if row < buf.height() {
            let actual = div.actual_state_root.as_deref().unwrap_or("<missing>");
            buf.write_str(
                crate::canvas::CellPos { col: 2, row },
                &format!("expected_root={} actual_root={actual}", div.expected_state_root),
                crate::canvas::CellStyle::ALERT,
            );
        }
        debug_assert!(row > start_row);
    }
}

struct RowRange {
    start: u16,
    max: u16,
}

fn draw_diff_entries(
    buf: &mut crate::canvas::ScreenBuffer,
    diff: &molten_core::fabric_observability::StateDiff,
    rows: RowRange,
) -> u16 {
    debug_assert!(rows.start <= rows.max);
    let mut row = rows.start;
    buf.write_str(
        crate::canvas::CellPos { col: 1, row },
        &format!("STATE DIFF (cursor {} -> {}):", diff.from_cursor, diff.to_cursor),
        crate::canvas::CellStyle::WARN,
    );
    row = row.saturating_add(1);
    for (key, value) in &diff.added {
        if row >= rows.max {
            break;
        }
        let preview = crate::views::entity::format_preview_bytes(value);
        buf.write_str(
            crate::canvas::CellPos { col: 2, row },
            &format!("+ {key} = {preview}"),
            crate::canvas::CellStyle::OK,
        );
        row = row.saturating_add(1);
    }
    for (key, change) in &diff.changed {
        if row >= rows.max {
            break;
        }
        let before = crate::views::entity::format_preview_bytes(&change.before);
        let after = crate::views::entity::format_preview_bytes(&change.after);
        buf.write_str(
            crate::canvas::CellPos { col: 2, row },
            &format!("~ {key}: {before} -> {after}"),
            crate::canvas::CellStyle::WARN,
        );
        row = row.saturating_add(1);
    }
    for (key, value) in &diff.removed {
        if row >= rows.max {
            break;
        }
        let preview = crate::views::entity::format_preview_bytes(value);
        buf.write_str(
            crate::canvas::CellPos { col: 2, row },
            &format!("- {key} = {preview}"),
            crate::canvas::CellStyle::ALERT,
        );
        row = row.saturating_add(1);
    }
    debug_assert!(row > rows.start);
    row
}

pub(super) const fn divergence_kind_label(
    kind: molten_core::fabric_observability::TimeTravelDivergenceKind,
) -> &'static str {
    match kind {
        molten_core::fabric_observability::TimeTravelDivergenceKind::MissingTurn => "missing-turn",
        molten_core::fabric_observability::TimeTravelDivergenceKind::TurnIndexMismatch => "turn-index-mismatch",
        molten_core::fabric_observability::TimeTravelDivergenceKind::CausalIndexMismatch => "causal-index-mismatch",
        molten_core::fabric_observability::TimeTravelDivergenceKind::StateRootMismatch => "state-root-mismatch",
        molten_core::fabric_observability::TimeTravelDivergenceKind::StateEntryMismatch => "state-entry-mismatch",
        molten_core::fabric_observability::TimeTravelDivergenceKind::EffectMismatch => "effect-mismatch",
        molten_core::fabric_observability::TimeTravelDivergenceKind::UnexpectedExtraTurn => "unexpected-extra-turn",
    }
}
