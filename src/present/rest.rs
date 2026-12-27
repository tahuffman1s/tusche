//! The clean-up of a picture that has come to rest.

use super::{Bufs, Flush, Given, Pass, Presenter};
use crate::panel::{Frame, Mode, Panel, Rect, Update};
use crate::tiles::{self, Join};

impl Presenter {
    /// The picture stands still: what was shown quick, once more in greys.
    pub(super) fn rest<P: Panel>(
        &mut self,
        now_ms: u64,
        panel: &mut P,
        pixels: &mut [u8],
        stride: usize,
        mut draw: impl FnMut(usize, Rect, Pass, &mut [u8]),
        b: &mut Bufs,
    ) -> Flush {
        let Some(rest) = self.opts.rest else {
            return Flush::Idle;
        };
        let still = if rest.each_tile {
            now_ms >= self.rest_after
        } else {
            self.sender.at_rest()
                && now_ms.saturating_sub(self.changed_ms) >= rest.still_ms
                && now_ms >= self.rest_after
        };
        if !still || !self.rough.contains(&true) || self.sender.room(now_ms) < rest.max_rects.max(1)
        {
            return Flush::Idle;
        }
        let Bufs {
            tiles,
            seen,
            cells,
            updates,
            scratch,
            ..
        } = b;
        tiles.clear();
        tiles.extend((0..self.grid.len()).filter(|&i| {
            self.rough[i]
                && (!rest.each_tile
                    || (!self.sender.marked(i)
                        && now_ms.saturating_sub(self.sent_ms[i]) >= rest.still_ms))
        }));
        let mut flash =
            rest.flash_wear > 0 && tiles.iter().any(|&i| self.wear[i] >= rest.flash_wear);
        if let Some(f) = rest.foresee {
            // Only where a shadow would be seen; the rest is as good as clean.
            seen.clear();
            seen.extend(tiles.iter().map(|&i| self.foreseen(i)));
            for (&i, &s) in tiles.iter().zip(seen.iter()) {
                if s < f.clean {
                    self.rough[i] = false;
                    self.stats.spared += 1;
                }
            }
            flash = f.flash > 0 && seen.iter().any(|&s| s >= f.flash);
            let mut k = 0;
            tiles.retain(|_| {
                k += 1;
                seen[k - 1] >= f.clean
            });
        }
        if tiles.is_empty() {
            return Flush::Idle;
        }
        for &i in tiles.iter() {
            draw(i, self.tile_rect(i), Pass::Clean, pixels);
        }
        // A grey update that drives only what changes does nothing for a tile that is
        // as the panel has it: such a tile is not sent (a flash drives every dot).
        let lazy = !panel.cleans_unchanged();
        self.lazy_grey = lazy;
        if lazy && !flash {
            tiles.retain(|&i| {
                let changed = self.differs(i, pixels, stride) != 0;
                if !changed {
                    self.rough[i] = false;
                    self.stats.spared += 1;
                }
                changed
            });
            if tiles.is_empty() {
                return Flush::Idle;
            }
        }
        // Nothing moves: the rectangles may take in tiles that are clean already.
        tiles::rects_into(tiles, self.grid, rest.max_rects, Join::Runs, scratch, cells);
        let mode = if flash { Mode::Flash } else { Mode::Grey };
        updates.clear();
        updates.extend(cells.iter().map(|c| Update {
            rect: self.cells_rect(c),
            mode,
        }));
        let height = pixels.len() / stride.max(1);
        let frame = Frame {
            pixels,
            width: stride,
            height,
        };
        if let Err(why) = panel.present(&frame, updates) {
            // Later: the picture stays as it is meanwhile.
            self.rest_after = now_ms + self.sender.pace().backoff_most_ms;
            return self.refused(why);
        }
        self.sender.flying_for(updates.len(), now_ms, rest.grey_ms);
        self.sender.freshen(tiles);
        for &i in tiles.iter() {
            self.count(i, Given::Screen(pixels), stride, mode, now_ms);
            self.keep(i, pixels, stride);
            self.rough[i] = false;
            if flash {
                self.wear[i] = 0;
            }
        }
        self.stats.presents += 1;
        self.stats.updates += updates.len() as u64;
        self.stats.rests += 1;
        Flush::Rested {
            tiles: tiles.len(),
            updates: updates.len(),
            flash,
        }
    }
}
