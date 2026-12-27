//! Files on disk: loading, safe saving, and recovery copies.

mod file;
mod recovery;

pub use file::{Fingerprint, LARGEST, LoadError, Loaded, SaveError, Saved, load, resolve, save};
pub use recovery::{Contents, Copy, Details, Store};
