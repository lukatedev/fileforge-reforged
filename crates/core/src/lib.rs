//! Engine: Scan -> Finding -> Policy -> Plan -> confirmation -> Apply -> Journal.
//! No UI and no network.

mod apply;
mod journal;
mod plan;
mod policy;
mod scan;

pub use apply::{Outcome, Report, Status, Step, apply, apply_with, recover, restore, restore_with};
pub use journal::{Entry, Journal, State};
pub use plan::{Action, Fingerprint, Item, Plan, Request, fingerprint};
pub use policy::{Level, Policy, normalize};
pub use scan::{Cancel, Child, ScanError, ScanOptions, Summary, mount_points, scan};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}: protected ({1})")]
    Protected(std::path::PathBuf, &'static str),
    #[error("{0}: not supported ({1})")]
    Unsupported(std::path::PathBuf, &'static str),
    #[error("the confirmed hash does not match this plan")]
    Unconfirmed,
    #[error("{0} is occupied; choose another name")]
    Occupied(std::path::PathBuf),
    #[error("journal: {0}")]
    Journal(#[from] rusqlite::Error),
    #[error("{0}: {1}")]
    Io(std::path::PathBuf, std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
