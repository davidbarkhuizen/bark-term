//! The arithmetic of scroll bars.

/// How much there is above, on and below the screen, in lines or rows.
#[derive(Clone, Copy, Debug)]
pub struct Extent {
    pub above: f64,
    pub on: f64,
    pub below: f64,
}

impl Extent {
    /// Where the handle starts on a bar of some height, and its size. There
    /// is none if everything is on screen.
    pub fn handle(&self, height: u16) -> Option<(u16, u16)> {
        let hidden = self.above + self.below;
        if hidden <= 0.0 || height == 0 {
            return None;
        }
        let rows = f64::from(height);
        let size = (rows * self.on / (hidden + self.on)).round();
        let size = size.min(rows - 1.0).max(1.0);
        let start = (self.above / hidden * (rows - size)).round();
        Some((start as u16, size as u16))
    }

    /// How much is above the screen once the handle starts at a row of the
    /// bar, or none if it cannot move.
    pub fn above_at(&self, height: u16, start: u16) -> Option<f64> {
        let (_, size) = self.handle(height)?;
        let free = height - size;
        let share = f64::from(start.min(free)) / f64::from(free);
        (free > 0).then_some((self.above + self.below) * share)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert!(at(0, height, shown).handle(height).is_none());
            for rows in (shown + 1..shown + 300).chain([10_000, 1_000_000]) {
                let first = at(0, height, rows);
                let (start, size) = first.handle(height).unwrap();
                assert_eq!(start, 0);
                if height == 1 {
                    assert_eq!((size, first.above_at(1, 0)), (1, None));
                    continue;
                }
                let free = height - size;
                assert!(size > 0 && free > 0);
                for start in 0..=free {
                    let top = first.above_at(height, start).unwrap().round() as usize;
                    let handle = at(top, height, rows).handle(height);
                    assert_eq!(handle, Some((start, size)), "{height} of {rows}");
                }
                let end = first.above_at(height, height);
                assert_eq!(end, Some((rows - shown) as f64));
            }
        }
        assert!(at(0, 0, 5).handle(0).is_none());
    }
}
