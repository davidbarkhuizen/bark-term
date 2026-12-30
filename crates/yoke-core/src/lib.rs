//! Text buffers, selections, edits, undo and in-file search.
//!
//! This crate knows nothing about files, terminals or drawing.

mod buffer;
mod format;
mod search;

pub use buffer::{Buffer, ByteEdit, Motion, NextMatch, Point, Selection, is_word, join};
pub use format::{Format, Indent, with_line_ends};
pub use ropey::{Rope, RopeSlice};
pub use search::{Query, Replacement, SearchError, explain, find_all, replace_all};
