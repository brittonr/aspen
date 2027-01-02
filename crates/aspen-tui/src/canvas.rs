//! Deterministic bounded [`ScreenBuffer`] for headless snapshot testing and `crossterm` rendering.
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]

use std::io::Write;

/// Maximum bounded terminal columns accepted by [`ScreenBuffer`].
pub const MAX_SCREEN_WIDTH: u16 = 240;
/// Maximum bounded terminal rows accepted by [`ScreenBuffer`].
pub const MAX_SCREEN_HEIGHT: u16 = 120;

/// Semantic foreground tone mapped to `crossterm` colors at terminal flush time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ColorTone {
    Default,
    Accent,
    Ok,
    Warn,
    Danger,
    Muted,
}

impl ColorTone {
    const fn to_crossterm_color(self) -> Option<crossterm::style::Color> {
        match self {
            Self::Default => None,
            Self::Accent => Some(crossterm::style::Color::Cyan),
            Self::Ok => Some(crossterm::style::Color::Green),
            Self::Warn => Some(crossterm::style::Color::Yellow),
            Self::Danger => Some(crossterm::style::Color::Red),
            Self::Muted => Some(crossterm::style::Color::DarkGrey),
        }
    }
}

/// Cell visual styling independent of host terminal state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellStyle {
    pub tone: ColorTone,
    pub is_bold: bool,
    pub is_inverted: bool,
}

impl CellStyle {
    pub const PLAIN: Self = Self {
        tone: ColorTone::Default,
        is_bold: false,
        is_inverted: false,
    };

    pub const HEADER: Self = Self {
        tone: ColorTone::Accent,
        is_bold: true,
        is_inverted: true,
    };

    pub const ALERT: Self = Self {
        tone: ColorTone::Danger,
        is_bold: true,
        is_inverted: false,
    };

    pub const OK: Self = Self {
        tone: ColorTone::Ok,
        is_bold: false,
        is_inverted: false,
    };

    pub const WARN: Self = Self {
        tone: ColorTone::Warn,
        is_bold: true,
        is_inverted: false,
    };

    pub const MUTED: Self = Self {
        tone: ColorTone::Muted,
        is_bold: false,
        is_inverted: false,
    };

    fn to_content_style(self) -> crossterm::style::ContentStyle {
        let mut style = crossterm::style::ContentStyle::new();
        style.foreground_color = self.tone.to_crossterm_color();
        if self.is_bold {
            style.attributes.set(crossterm::style::Attribute::Bold);
        }
        if self.is_inverted {
            style.attributes.set(crossterm::style::Attribute::Reverse);
        }
        style
    }
}

/// Single deterministic character cell in a [`ScreenBuffer`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub style: CellStyle,
}

impl Cell {
    pub const BLANK: Self = Self {
        ch: ' ',
        style: CellStyle::PLAIN,
    };
}

/// Terminal grid dimensions for [`ScreenBuffer`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenSize {
    pub width: u16,
    pub height: u16,
}

/// Zero-based `(col, row)` cell coordinates within a [`ScreenBuffer`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellPos {
    pub col: u16,
    pub row: u16,
}

/// Bounded 2D terminal cell grid supporting headless plain-text snapshots and `crossterm` output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenBuffer {
    width: u16,
    height: u16,
    cells: Vec<Cell>,
}

impl ScreenBuffer {
    /// Allocate a bounded screen buffer clamped to `1..=MAX_SCREEN_WIDTH` by
    /// `1..=MAX_SCREEN_HEIGHT`.
    #[must_use]
    pub fn new(size: ScreenSize) -> Self {
        let bounded_w = size.width.clamp(1, MAX_SCREEN_WIDTH);
        let bounded_h = size.height.clamp(1, MAX_SCREEN_HEIGHT);
        let total = usize::from(bounded_w).saturating_mul(usize::from(bounded_h));
        Self {
            width: bounded_w,
            height: bounded_h,
            cells: vec![Cell::BLANK; total],
        }
    }

    #[must_use]
    pub const fn width(&self) -> u16 {
        self.width
    }

    #[must_use]
    pub const fn height(&self) -> u16 {
        self.height
    }

    /// Clear all cells to blank spaces with plain styling.
    pub fn clear(&mut self) {
        self.cells.fill(Cell::BLANK);
    }

    /// Read one cell if `pos` is within bounds.
    #[must_use]
    pub fn cell(&self, pos: CellPos) -> Option<Cell> {
        let index = self.index_of(pos)?;
        self.cells.get(index).copied()
    }

    /// Set a single cell if `pos` is within bounds, normalizing control chars to spaces.
    pub fn set_cell(&mut self, pos: CellPos, ch: char, style: CellStyle) {
        let Some(index) = self.index_of(pos) else {
            return;
        };
        let safe_ch = if ch.is_control() { ' ' } else { ch };
        if let Some(slot) = self.cells.get_mut(index) {
            *slot = Cell { ch: safe_ch, style };
        }
    }

    /// Write a single-line string starting at `pos`, clipping deterministically at `width`.
    pub fn write_str(&mut self, pos: CellPos, text: &str, style: CellStyle) {
        if pos.row >= self.height || pos.col >= self.width {
            return;
        }
        debug_assert!(pos.row < self.height && pos.col < self.width);
        let mut cursor_col = pos.col;
        for ch in text.chars() {
            if cursor_col >= self.width || ch == '\n' || ch == '\r' {
                break;
            }
            self.set_cell(
                CellPos {
                    col: cursor_col,
                    row: pos.row,
                },
                ch,
                style,
            );
            cursor_col = cursor_col.saturating_add(1);
        }
        debug_assert!(cursor_col <= self.width);
    }

    /// Fill an entire row with `ch` and `style`.
    pub fn fill_row(&mut self, row: u16, ch: char, style: CellStyle) {
        if row >= self.height {
            return;
        }
        for col in 0..self.width {
            self.set_cell(CellPos { col, row }, ch, style);
        }
    }

    /// Render a deterministic header bar across `row` with left-aligned title text.
    pub fn write_header_bar(&mut self, row: u16, title: &str) {
        self.fill_row(row, ' ', CellStyle::HEADER);
        self.write_str(CellPos { col: 1, row }, title, CellStyle::HEADER);
    }

    /// Render a horizontal rule across `row`.
    pub fn write_divider(&mut self, row: u16) {
        self.fill_row(row, '-', CellStyle::MUTED);
    }

    /// Render the buffer to a deterministic multi-line plain-text snapshot (trimming trailing
    /// spaces per line) for headless golden tests.
    #[must_use]
    pub fn render_plain_text(&self) -> String {
        let mut out = String::with_capacity(self.cells.len().saturating_add(usize::from(self.height)));
        let mut line = String::with_capacity(usize::from(self.width));
        for row in 0..self.height {
            let start = usize::from(row).saturating_mul(usize::from(self.width));
            let end = start.saturating_add(usize::from(self.width));
            if let Some(slice) = self.cells.get(start..end) {
                line.clear();
                for cell in slice {
                    line.push(cell.ch);
                }
                out.push_str(line.trim_end());
            }
            if row.saturating_add(1) < self.height {
                out.push('\n');
            }
        }
        out
    }

    /// Flush this buffer to any `Write` sink using `crossterm` escape sequences.
    ///
    /// # Errors
    /// Returns any underlying I/O error from `out`.
    pub fn flush_to_writer<W: Write>(&self, out: &mut W) -> std::io::Result<()> {
        debug_assert_eq!(self.cells.len(), usize::from(self.width).saturating_mul(usize::from(self.height)));
        crossterm::queue!(out, crossterm::terminal::Clear(crossterm::terminal::ClearType::All))?;
        for row in 0..self.height {
            crossterm::queue!(out, crossterm::cursor::MoveTo(0, row))?;
            let start = usize::from(row).saturating_mul(usize::from(self.width));
            let end = start.saturating_add(usize::from(self.width));
            let Some(slice) = self.cells.get(start..end) else {
                continue;
            };
            let mut run_start = 0_usize;
            while run_start < slice.len() {
                let style = slice[run_start].style;
                let mut run_end = run_start.saturating_add(1);
                while run_end < slice.len() && slice[run_end].style == style {
                    run_end = run_end.saturating_add(1);
                }
                let text: String = slice[run_start..run_end].iter().map(|cell| cell.ch).collect();
                let styled = crossterm::style::StyledContent::new(style.to_content_style(), text);
                crossterm::queue!(out, crossterm::style::PrintStyledContent(styled))?;
                run_start = run_end;
            }
            debug_assert_eq!(run_start, slice.len());
        }
        out.flush()
    }

    fn index_of(&self, pos: CellPos) -> Option<usize> {
        if pos.col >= self.width || pos.row >= self.height {
            return None;
        }
        let cell_index =
            usize::from(pos.row).checked_mul(usize::from(self.width))?.checked_add(usize::from(pos.col))?;
        (cell_index < self.cells.len()).then_some(cell_index)
    }
}
