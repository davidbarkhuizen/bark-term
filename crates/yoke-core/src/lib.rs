//! Text buffers, selections, edits, undo and in-file search.
//!
//! This crate knows nothing about files, terminals or drawing.

mod buffer;
mod format;
mod search;

pub use buffer::{Buffer, ByteEdit, Motion, NextMatch, Point, Selection, join};
pub use format::{Format, Indent};
pub use ropey::{Rope, RopeSlice};
pub use search::{Query, Replacement, SearchError, find_all, replace_all};
