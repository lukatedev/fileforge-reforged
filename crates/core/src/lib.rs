//! Engine: Scan -> Finding -> Policy -> Plan -> confirmation -> Apply -> Journal.
//! No UI and no network.

mod apply;
mod catalog;
mod duplicates;
pub mod export;
mod files;
mod journal;
mod organize;
mod plan;
mod policy;
pub mod programs;
mod rules;
mod scan;
mod settings;
pub mod startup;
pub mod system;
mod watch;

pub use catalog::{
    CommandText, Detection, Env, Finding, Kind, Os, Rule as CleanupRule, Text, command_texts,
    rules as cleanup_rules,
};
pub use duplicates::{DuplicateFinder, Group, resolve};
pub use files::{Catalog, Exclusions, FileInfo, Filter, OTHERS, Tags, collect};
pub use organize::{Organize, Organizer, Preview, empty_folders, preview, undo};
pub use rules::{Conditions, Rule};
pub use settings::{Conflicts, Keep, Language, Mode, Profiles, Settings, Theme, Watch};
pub use watch::{WatchService, WatchStatus};

pub use apply::{
    Outcome, Report, Status, Step, apply, apply_with, expired, purge, recover, restore,
    restore_with,
};
pub use journal::{Entry, Journal, State};
pub use plan::{Action, Fingerprint, Item, Plan, PlannedCommand, Request, fingerprint};
pub use policy::{Level, Policy, normalize};
pub use scan::{Cancel, Child, ScanError, ScanOptions, Summary, mount_points, scan, walk};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}: protected ({1})")]
    Protected(std::path::PathBuf, &'static str),
    #[error("{0}: not supported ({1})")]
    Unsupported(std::path::PathBuf, &'static str),
    #[error("close {0} first")]
    AppOpen(String),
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
