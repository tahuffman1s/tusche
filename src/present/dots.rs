//! Dot by dot: when each dot will have finished turning, and what the panel is given
//! meanwhile.

use super::Presenter;

impl Presenter {
    /// Tile `i` as the panel can take it now, into `out`, and how many dots go and how
    /// many must wait. Dot by dot (`whole` none): the dots that are free and should be
    /// other than they are go, the rest stay as the panel has them. By its speed
    /// (`whole` a percentage): every dot that should change goes, on its way or not,
    /// unless more than that share of them are on their way: then none goes.
    pub(super) fn stage(
        &mut self,
        i: usize,
        pixels: &[u8],
        stride: usize,
        now_ms: u64,
        whole: Option<u8>,
    ) -> (usize, usize) {
        let (t, w) = (self.tile, self.area.w as usize);
        let (x, y) = (i % self.grid.cols * t, i / self.grid.cols * t);
        let (mut free, mut busy) = (0, 0);
        // A tile past its last dot has none on its way; otherwise each dot says.
        let (idle, now16, span) = (self.tile_busy[i] <= now_ms, now_ms as u16, self.span);
        for row in y..y + t {
            let o = (self.area.y as usize + row) * stride + self.area.x as usize + x;
            let at = row * w + x;
            if pixels[o..o + t] == self.shown[at..at + t] {
                continue;
            }
            for k in 0..t {
                if pixels[o + k] != self.shown[at + k] {
                    if idle || self.busy[at + k].wrapping_sub(now16).wrapping_sub(1) >= span {
                        self.out[o + k] = pixels[o + k];
                        free += 1;
                    } else {
                        busy += 1;
                    }
                }
            }
        }
        let Some(percent) = whole else {
            return (free, busy);
        };
        if busy * 100 > (free + busy) * percent as usize {
            // Too much of it is on its way: nothing of it goes.
            self.land(i, stride, false);
            return (0, free + busy);
        }
        if busy > 0 {
            for row in y..y + t {
                let o = (self.area.y as usize + row) * stride + self.area.x as usize + x;
                self.out[o..o + t].copy_from_slice(&pixels[o..o + t]);
            }
        }
        (free + busy, 0)
    }

    /// Dot by dot: tile `i` is about to have dots on their way for `ms` from `now_ms`.
    /// If it had none, what its dots say is old and is forgotten first.
    pub(super) fn engage(&mut self, i: usize, now_ms: u64, ms: u64) {
        let ms = ms.min(60_000);
        let (t, w) = (self.tile, self.area.w as usize);
        let (x, y) = (i % self.grid.cols * t, i / self.grid.cols * t);
        if self.tile_busy[i] <= now_ms {
            for row in y..y + t {
                self.busy[row * w + x..row * w + x + t].fill(now_ms as u16);
            }
        }
        self.tile_busy[i] = self.tile_busy[i].max(now_ms + ms);
        self.span = self.span.max(ms as u16);
    }

    /// Dot by dot: tile `i` goes to the panel as `out` has it: the dots that change are
    /// on their way for `ms` from `now_ms`, and one that was topped up for as much
    /// longer as that took (its turn pays the top-up back). Before the ghost counts the
    /// tile and before it is kept.
    pub(super) fn stamp(&mut self, i: usize, stride: usize, now_ms: u64, ms: u64) {
        let (t, w) = (self.tile, self.area.w as usize);
        let (x, y) = (i % self.grid.cols * t, i / self.grid.cols * t);
        let pays = match (&self.ghost, self.opts.top_up) {
            (Some(_), Some(top)) => top.takes_ms.min(1000),
            _ => 0,
        };
        self.engage(i, now_ms, ms + pays);
        for row in y..y + t {
            let o = (self.area.y as usize + row) * stride + self.area.x as usize + x;
            let at = row * w + x;
            if self.out[o..o + t] == self.shown[at..at + t] {
                continue;
            }
            for k in 0..t {
                if self.out[o + k] != self.shown[at + k] {
                    let topped =
                        pays > 0 && self.ghost.as_ref().is_some_and(|g| g.is_topped(at + k));
                    self.busy[at + k] = (now_ms + ms + if topped { pays } else { 0 }) as u16;
                }
            }
        }
    }

    /// Dot by dot: the panel took tile `i` as `out` has it, or did not (`out` is put
    /// back).
    pub(super) fn land(&mut self, i: usize, stride: usize, took: bool) {
        let (t, w) = (self.tile, self.area.w as usize);
        let (x, y) = (i % self.grid.cols * t, i / self.grid.cols * t);
        for row in y..y + t {
            let o = (self.area.y as usize + row) * stride + self.area.x as usize + x;
            let at = row * w + x;
            if self.out[o..o + t] == self.shown[at..at + t] {
                continue;
            }
            if took {
                self.shown[at..at + t].copy_from_slice(&self.out[o..o + t]);
            } else {
                self.out[o..o + t].copy_from_slice(&self.shown[at..at + t]);
            }
        }
    }
}
