//! The top-up: which tiles are driven a little further, and what is kept of it.

use super::{Bufs, Given, Presenter};
use crate::panel::{Mode, Panel, Update};
use crate::present::TopUp;
use crate::tiles::{self, Join};

impl Presenter {
    /// How long a dot takes to turn, for a top-up: one that was turned sooner is on its
    /// way and is left alone.
    pub(super) fn top_turn(&self, top: &TopUp) -> u64 {
        if self.direct {
            self.direct_of(top.turn_ms)
        } else {
            top.turn_ms
        }
    }

    /// Which tiles are topped up now, where the panel can: into `b.tops`, and as updates
    /// into `b.top_updates` (both empty when none is). `b.sent` are the tiles that go
    /// out in a quick mode in the same call, as `used` updates.
    pub(super) fn top_plan<P: Panel>(
        &mut self,
        now_ms: u64,
        panel: &P,
        pixels: &[u8],
        stride: usize,
        used: usize,
        b: &mut Bufs,
    ) {
        b.tops.clear();
        b.top_updates.clear();
        let Some(top) = self.opts.top_up else { return };
        if now_ms < self.top_after
            || !self.short.contains(&true)
            || !panel.supports(Mode::TopUp)
            || self.sender.room(now_ms) < used + top.max_rects.max(1)
        {
            return;
        }
        let turn = self.top_turn(&top);
        // Dot by dot the panel is given the picture as it has it; otherwise the screen,
        // of which a tile that waits to go is not as the panel has it.
        let paced = self.out.len() == pixels.len();
        b.going.clear();
        b.going.resize(self.grid.len(), false);
        b.sent.iter().for_each(|&i| b.going[i] = true);
        for i in 0..self.grid.len() {
            if !self.short[i] {
                continue;
            }
            let stood = !b.going[i] && now_ms.saturating_sub(self.sent_ms[i]) >= turn;
            if top.moving {
                // Every dot's turn while it moves; once more when it stands.
                if !stood && now_ms.saturating_sub(self.looked_ms[i]) < turn {
                    continue;
                }
                self.looked_ms[i] = now_ms;
            } else if !stood
                || self.sender.marked(i)
                || (!paced && self.differs(i, pixels, stride) != 0)
            {
                continue;
            }
            // When it stands it is looked at for the last time: what is foreseen on it
            // changes only when it is sent again.
            self.short[i] = !stood;
            if self.ripe(i, now_ms, turn) >= top.from {
                b.tops.push(i);
            }
        }
        if b.tops.is_empty() {
            return;
        }
        tiles::rects_into(
            &b.tops,
            self.grid,
            top.max_rects.max(1),
            Join::Runs,
            &mut b.scratch,
            &mut b.top_cells,
        );
        b.top_updates.extend(b.top_cells.iter().map(|c| Update {
            rect: self.clipped(self.cells_rect(c)),
            mode: Mode::TopUp,
        }));
    }

    /// The panel took the top-up planned: the ghost counts it, and dot by dot the dots
    /// it drives are on their way meanwhile.
    pub(super) fn top_done(&mut self, now_ms: u64, pixels: &[u8], stride: usize, b: &mut Bufs) {
        let Some(top) = self.opts.top_up else { return };
        if b.top_updates.is_empty() {
            return;
        }
        self.sender
            .flying_for(b.top_updates.len(), now_ms, top.takes_ms);
        let turn = self.top_turn(&top);
        let paced = self.out.len() == pixels.len();
        // The rectangles may take in tiles between those foreseen: what is as the panel
        // has it there, has arrived and is short is topped up too.
        for c in b.top_cells.iter() {
            for row in c.row..c.row + c.rows {
                for col in c.col..c.col + c.cols {
                    let i = row * self.grid.cols + col;
                    if paced {
                        self.hold(i, now_ms, top.takes_ms, turn);
                        self.count(i, Given::Same, stride, Mode::TopUp, now_ms);
                    } else {
                        self.count(i, Given::Screen(pixels), stride, Mode::TopUp, now_ms);
                    }
                }
            }
        }
        self.stats.topped += b.tops.len() as u64;
    }

    /// The panel refused the top-up planned: later.
    pub(super) fn top_back(&mut self, now_ms: u64, b: &mut Bufs) {
        if b.tops.is_empty() {
            return;
        }
        self.top_after = now_ms + self.sender.pace().backoff_ms;
        b.tops.iter().for_each(|&i| self.short[i] = true);
        b.tops.clear();
        b.top_updates.clear();
    }

    /// Dot by dot: the dots of tile `i` that a top-up drives now are on their way for
    /// `takes` ms: none is asked to turn meanwhile.
    pub(super) fn hold(&mut self, i: usize, now_ms: u64, takes: u64, turn_ms: u64) {
        let Some(ghost) = &self.ghost else { return };
        let (t, w) = (self.tile, self.area.w as usize);
        let (x, y) = (i % self.grid.cols * t, i / self.grid.cols * t);
        if !(y..y + t).any(|row| ghost.any_off(x, row, t)) {
            return;
        }
        self.engage(i, now_ms, takes);
        let Some(ghost) = &self.ghost else { return };
        let (now16, span, takes) = (now_ms as u16, self.span, takes.min(60_000) as u16);
        for row in y..y + t {
            for k in row * w + x..row * w + x + t {
                let left = self.busy[k].wrapping_sub(now16);
                if (left.wrapping_sub(1) >= span || left < takes)
                    && ghost.is_ripe(k, now_ms, turn_ms)
                {
                    self.busy[k] = now16.wrapping_add(takes);
                }
            }
        }
    }
}
