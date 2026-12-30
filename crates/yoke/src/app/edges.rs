//! The edges that can be moved: that of the workspace tree, and that between a
//! text and its preview.

use yoke_tui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use yoke_tui::ratatui::layout::Rect;

use super::App;

/// Narrower than this, the preview takes the place of the source.
pub(super) const BESIDE: u16 = 80;

/// The fewest columns of the source, of the preview with its edge, and of all
/// that is beside the tree.
const NARROWEST: u16 = 20;

/// The widest that the tree gets by itself.
const USUAL_TREE: u16 = 32;

const NARROWEST_TREE: u16 = 10;

/// How far a command moves an edge.
const STEP: u16 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// On the right of the workspace tree.
    Tree,
    /// On the left of the preview.
    Preview,
}

/// Both are the same for every tab.
pub struct Edges {
    /// The columns that the user gave to the tree.
    tree: Option<u16>,
    /// The columns of the source, of how many. It keeps its share when the
    /// window changes.
    share: (u16, u16),
    /// Which one the mouse holds, and at which of its columns.
    held: Option<(Side, u16)>,
    /// The one that the mouse is on.
    pointed: Option<Side>,
}

const HALF: (u16, u16) = (1, 2);

impl Default for Edges {
    fn default() -> Self {
        Self {
            tree: None,
            share: HALF,
            held: None,
            pointed: None,
        }
    }
}

impl Edges {
    /// How many columns of the window the tree gets, with its edge.
    pub fn tree_width(&self, window: u16) -> u16 {
        match self.tree {
            Some(chosen) if tree_moves(window) => chosen.clamp(NARROWEST_TREE, window - NARROWEST),
            _ => USUAL_TREE.min(window / 3),
        }
    }

    fn set_tree(&mut self, columns: u16, window: u16) {
        self.tree = Some(columns);
        // What is beyond the limits must not come back in a wider window.
        self.tree = Some(self.tree_width(window));
    }

    /// How many columns of an area the source gets.
    fn source_width(&self, width: u16) -> u16 {
        let (left, of) = self.share;
        let left = u32::from(width) * u32::from(left) / u32::from(of);
        within(left as u16, width)
    }

    fn set_source(&mut self, left: u16, width: u16) {
        self.share = (within(left, width), width);
    }

    pub fn let_go(&mut self) {
        self.held = None;
        self.pointed = None;
    }

    /// Whether to show that it can be moved.
    pub fn stands_out(&self, side: Side) -> bool {
        self.pointed == Some(side) || self.held.is_some_and(|(held, _)| held == side)
    }

    /// Splits an area into the source and its preview. Either can be missing.
    pub fn split(&self, area: Rect, focused: bool) -> (Option<Rect>, Option<Rect>) {
        if area.width >= BESIDE {
            let left = self.source_width(area.width);
            let source = Rect {
                width: left,
                ..area
            };
            let preview = Rect {
                x: area.x + left,
                width: area.width - left,
                ..area
            };
            (Some(source), Some(preview))
        } else if focused {
            (None, Some(area))
        } else {
            (Some(area), None)
        }
    }
}

/// Whether there is room to move the edge of the tree. From here on, its
/// usual width is within the limits.
pub fn tree_moves(window: u16) -> bool {
    window >= NARROWEST_TREE + NARROWEST
}

/// Leaves enough for both sides. There is an edge only from `BESIDE` columns.
fn within(left: u16, width: u16) -> u16 {
    left.clamp(NARROWEST, width.max(BESIDE) - NARROWEST)
}

impl App {
    /// Moves the edge of the preview by a command. To no side is back to the
    /// middle.
    pub(super) fn move_preview_edge(&mut self, right: Option<bool>) {
        if self.places.edge.is_none() {
            self.notice = "the preview is not beside the text".into();
            return;
        }
        let width = self.places.text.width;
        let left = self.edges.source_width(width);
        match right {
            Some(true) => self.edges.set_source(left + STEP, width),
            Some(false) => self.edges.set_source(left - STEP, width),
            None => self.edges.share = HALF,
        }
    }

    /// Makes the tree wider or narrower by a command, or as wide as usual.
    pub(super) fn move_tree_edge(&mut self, wider: Option<bool>) {
        if self.need_workspace().is_none() {
            return;
        }
        // Not its place on screen, as the tree may have been shown since.
        let window = self.places.window;
        if self.tree.as_ref().is_some_and(|tree| !tree.visible) {
            self.notice = "the workspace tree is hidden".into();
        } else if !tree_moves(window) {
            self.notice = "the window is too narrow to move the edge of the tree".into();
        } else {
            let width = self.edges.tree_width(window);
            match wider {
                Some(true) => self.edges.set_tree(width + STEP, window),
                Some(false) => self.edges.set_tree(width - STEP, window),
                None => self.edges.tree = None,
            }
        }
    }

    /// Uses the mouse if it is for an edge. The end of a drag may never be
    /// reported, so anything but dragging on and the wheel ends it.
    pub(super) fn mouse_on_edge(&mut self, mouse: MouseEvent) -> bool {
        let held = self.edges.held.take();
        let edge = |side| match side {
            Side::Tree => self.places.tree_edge,
            Side::Preview => self.places.edge,
        };
        let at = (mouse.column, mouse.row).into();
        let over = [Side::Tree, Side::Preview].into_iter().find_map(|side| {
            let edge = edge(side).filter(|edge| edge.contains(at))?;
            Some((side, mouse.column - edge.x))
        });
        let still = matches!(
            mouse.kind,
            MouseEventKind::Moved | MouseEventKind::Up(MouseButton::Left)
        );
        self.edges.pointed = over.filter(|_| still).map(|(side, _)| side);
        match (mouse.kind, held) {
            (MouseEventKind::Down(MouseButton::Left), _) => {
                self.edges.held = over;
                over.is_some()
            }
            (MouseEventKind::Drag(MouseButton::Left), Some((side, column)))
                if edge(side).is_some() =>
            {
                let (tree, text) = (self.places.tree, self.places.text);
                let left = |area: Rect| mouse.column.saturating_sub(area.x + column);
                match side {
                    Side::Tree => {
                        // The edge is the last of its columns.
                        let columns = left(tree).saturating_add(1);
                        self.edges.set_tree(columns, self.places.window);
                    }
                    Side::Preview => self.edges.set_source(left(text), text.width),
                }
                self.edges.held = held;
                true
            }
            (MouseEventKind::ScrollUp | MouseEventKind::ScrollDown, _) => {
                self.edges.held = held;
                false
            }
            (MouseEventKind::Up(MouseButton::Left), Some(_)) => true,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usual_width_of_the_tree_is_as_before() {
        for window in 0..=300 {
            let mut edges = Edges::default();
            let usual = edges.tree_width(window);
            assert_eq!(usual, 32.min(window / 3));
            // A width that was chosen never leaves too little.
            for columns in [0, 25, 400] {
                edges.set_tree(columns, window);
                let width = edges.tree_width(window);
                if tree_moves(window) {
                    assert!((10..=window - 20).contains(&width) && usual >= 10);
                } else {
                    assert_eq!(width, usual);
                }
            }
        }
    }
}
