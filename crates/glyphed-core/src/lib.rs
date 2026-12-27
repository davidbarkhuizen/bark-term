//! Text buffers, selections, edits, undo and in-file search.
//!
//! This crate knows nothing about files, terminals or drawing.

mod buffer;
mod search;

pub use buffer::{Buffer, ByteEdit, Motion, Point, Selection};
pub use ropey::{Rope, RopeSlice};
pub use search::{Query, SearchError, find_all};
