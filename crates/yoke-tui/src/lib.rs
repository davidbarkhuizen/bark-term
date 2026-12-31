//! Terminal input and drawing.

mod bar;
mod check;
mod clipboard;
mod dialog;
mod field;
mod input;
mod preview;
mod terminal;
mod theme;
mod view;

pub use bar::Extent;
pub use check::check;
pub use clipboard::{Clipboard, ClipboardReply, LineEnds, is_remote, send_to_terminal};
pub use dialog::{DialogRequest, Part, Show, folded, start_dialog};
pub use field::Field;
pub use input::{Event, Input, key_name, start as start_input};
pub use preview::{Look, PageRequest, Place, Sheet, start_preview};
pub use terminal::Session;
pub use theme::{THEMES, Theme};
pub use view::{View, copyable, printable};
pub use {crossterm, ratatui};

/// Stands before what the user writes to a model. It is only drawn.
const MARK: &str = "> ";
