//! The arithmetic of scroll bars.

use ratatui::layout::Rect;

/// How much there is above, on and below the screen, in lines or rows.
#[derive(Clone, Copy, Debug)]
pub struct Extent {
    pub above: f64,
    pub on: f64,
    pub below: f64,
}

impl Extent {
    /// The handle on a bar, or none if everything is on screen.
    pub fn handle(&self, bar: Rect) -> Option<Rect> {
        let hidden = self.above + self.below;
        if hidden <= 0.0 || bar.is_empty() {
            return None;
        }
        let rows = f64::from(bar.height);
        let size = (rows * self.on / (hidden + self.on)).round();
        let size = size.min(rows - 1.0).max(1.0);
        let start = (self.above / hidden * (rows - size)).round();
        Some(Rect {
            y: bar.y + start as u16,
            height: size as u16,
            ..bar
        })
    }

    /// How much is above the screen once the handle starts at a row of the
    /// screen, or at the end that is nearest. None if it cannot move.
    pub fn above_at(&self, bar: Rect, y: u16) -> Option<f64> {
        let free = bar.height - self.handle(bar)?.height;
        let start = y.saturating_sub(bar.y).min(free);
        let share = f64::from(start) / f64::from(free);
        (free > 0).then_some((self.above + self.below) * share)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Its first row is not that of the screen.
    fn bar(height: u16) -> Rect {
        Rect::new(7, 3, 1, height)
    }

    fn at(top: usize, height: u16, rows: usize) -> Extent {
        Extent {
            above: top as f64,
            on: f64::from(height),
            below: (rows - usize::from(height) - top) as f64,
        }
    }

    #[test]
    fn a_handle_reaches_both_ends_and_stays_where_it_is_put() {
        for height in 1..=60 {
            let shown = usize::from(height);
            let bar = bar(height);
            assert!(at(0, height, shown).handle(bar).is_none());
            for rows in (shown + 1..shown + 300).chain([10_000, 1_000_000]) {
                let first = at(0, height, rows);
                let handle = first.handle(bar).unwrap();
                assert_eq!((handle.x, handle.y, handle.width), (7, 3, 1));
                if height == 1 {
                    assert_eq!((handle.height, first.above_at(bar, 3)), (1, None));
                    continue;
                }
                assert!(handle.height > 0 && handle.height < height);
                for y in 3..=bar.bottom() - handle.height {
                    let top = first.above_at(bar, y).unwrap().round() as usize;
                    let there = at(top, height, rows).handle(bar);
                    assert_eq!(there, Some(Rect { y, ..handle }), "{height} of {rows}");
                }
                assert_eq!(first.above_at(bar, 0), Some(0.0));
                let end = first.above_at(bar, bar.bottom());
                assert_eq!(end, Some((rows - shown) as f64));
            }
        }
        assert!(at(0, 0, 5).handle(bar(0)).is_none());
    }
}
