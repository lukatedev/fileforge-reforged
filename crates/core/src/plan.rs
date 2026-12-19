use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::scan::{device, is_link};
use crate::{Error, Level, Policy, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    /// Gone for good. Only for regenerable content and empty folders.
    Delete,
    Quarantine,
    Move,
    Copy,
    /// Only in the journal; commands are planned apart from paths.
    Command,
}

/// What must still be true when the action runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fingerprint {
    pub is_dir: bool,
    pub size: u64,
    pub entries: u64,
    pub modified: i64,
    pub device: u64,
    pub inode: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub path: PathBuf,
    pub action: Action,
    pub level: Level,
    pub fingerprint: Fingerprint,
    /// Where a move or copy puts it.
    pub destination: Option<PathBuf>,
    /// The identical file that stays, for duplicates.
    pub keeper: Option<PathBuf>,
    /// Applications that must be closed.
    pub apps: Vec<String>,
    /// A rule vouches that the databases inside are rebuilt by their application.
    pub databases: bool,
}

/// A package manager or system action, named by an id from a fixed table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedCommand {
    pub id: String,
    /// What it will remove, as previewed.
    pub targets: Vec<String>,
    pub privileged: bool,
}

pub struct Request {
    pub path: PathBuf,
    pub action: Action,
    /// The level the catalog gave it; the policy can only make it stricter.
    pub level: Level,
    pub destination: Option<PathBuf>,
    pub keeper: Option<PathBuf>,
    pub apps: Vec<String>,
    pub databases: bool,
}

impl Request {
    fn new(path: impl Into<PathBuf>, action: Action, level: Level) -> Self {
        Self {
            path: path.into(),
            action,
            level,
            destination: None,
            keeper: None,
            apps: Vec::new(),
            databases: false,
        }
    }

    pub fn delete(path: impl Into<PathBuf>) -> Self {
        Self::new(path, Action::Delete, Level::Safe)
    }

    pub fn quarantine(path: impl Into<PathBuf>) -> Self {
        Self::new(path, Action::Quarantine, Level::Review)
    }

    pub fn move_to(path: impl Into<PathBuf>, destination: impl Into<PathBuf>) -> Self {
        let mut request = Self::new(path, Action::Move, Level::Review);
        request.destination = Some(destination.into());
        request
    }

    pub fn copy_to(path: impl Into<PathBuf>, destination: impl Into<PathBuf>) -> Self {
        Self {
            action: Action::Copy,
            ..Self::move_to(path, destination)
        }
    }
}

/// Immutable once built: the hash covers every field of every item.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plan {
    items: Vec<Item>,
    #[serde(default)]
    commands: Vec<PlannedCommand>,
    hash: String,
}

fn modified(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as i64)
}

fn inode(_meta: &std::fs::Metadata) -> u64 {
    #[cfg(unix)]
    return std::os::unix::fs::MetadataExt::ino(_meta);
    #[cfg(not(unix))]
    0
}

/// Resolves links in the parent folders, so a stored path cannot be redirected later.
pub(crate) fn real_path(path: &Path) -> Result<PathBuf> {
    let io = |e| Error::Io(path.into(), e);
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(Error::Protected(
            path.into(),
            "filesystem root or top level folder",
        ));
    };
    let parent = std::fs::canonicalize(parent).map_err(io)?;
    // Windows canonical paths carry a verbatim prefix that other tools reject.
    let text = parent.to_str().and_then(|s| s.strip_prefix(r"\\?\"));
    Ok(text.map(PathBuf::from).unwrap_or(parent).join(name))
}

/// Resolves the part of a destination that already exists.
fn real_destination(path: &Path) -> Result<PathBuf> {
    let existing = path.ancestors().skip(1).find(|a| a.exists());
    let Some(existing) = existing else {
        return Err(Error::Unsupported(path.into(), "no such destination"));
    };
    let rest = path
        .strip_prefix(existing)
        .map_err(|_| Error::Unsupported(path.into(), "bad destination"))?;
    let canonical = std::fs::canonicalize(existing).map_err(|e| Error::Io(path.into(), e))?;
    let text = canonical.to_str().and_then(|s| s.strip_prefix(r"\\?\"));
    Ok(text.map(PathBuf::from).unwrap_or(canonical).join(rest))
}

/// Walks a target and refuses it if anything inside is protected, mounted or elsewhere.
pub fn fingerprint(
    path: &Path,
    policy: &Policy,
    mounts: &[PathBuf],
    databases: bool,
) -> Result<Fingerprint> {
    let io = |p: &Path, e| Error::Io(p.into(), e);
    let meta = std::fs::symlink_metadata(path).map_err(|e| io(path, e))?;
    // A broken link leads nowhere, so it can be removed as the file it is.
    let dangling = meta.is_symlink()
        && std::fs::metadata(path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
    if is_link(&meta) && !dangling {
        return Err(Error::Unsupported(path.into(), "link"));
    }
    if !dangling && !meta.is_dir() && !meta.is_file() {
        return Err(Error::Unsupported(path.into(), "special file"));
    }
    let mut print = Fingerprint {
        is_dir: meta.is_dir(),
        size: if meta.is_file() { meta.len() } else { 0 },
        entries: 0,
        modified: modified(&meta),
        device: device(&meta),
        inode: inode(&meta),
    };
    let mounts: HashSet<&PathBuf> = mounts.iter().collect();
    if mounts.contains(&path.to_path_buf()) {
        return Err(Error::Protected(path.into(), "mount point"));
    }
    let mut pending = if meta.is_dir() {
        vec![path.to_path_buf()]
    } else {
        Vec::new()
    };
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).map_err(|e| io(&dir, e))? {
            let child = entry.map_err(|e| io(&dir, e))?.path();
            let meta = std::fs::symlink_metadata(&child).map_err(|e| io(&child, e))?;
            if let Some(reason) = policy.protection_of(&child, databases) {
                return Err(Error::Protected(child, reason));
            }
            print.entries += 1;
            print.modified = print.modified.max(modified(&meta));
            // A link inside is removed or moved as a link; its target is never visited.
            if is_link(&meta) {
                continue;
            }
            if mounts.contains(&child) || device(&meta) != print.device {
                return Err(Error::Protected(child, "another disk or mount"));
            }
            if meta.is_dir() {
                pending.push(child);
            } else {
                print.size += meta.len();
            }
        }
    }
    Ok(print)
}

impl Plan {
    pub fn build(requests: Vec<Request>, policy: &Policy, mounts: &[PathBuf]) -> Result<Self> {
        let mut items: Vec<Item> = Vec::new();
        let mut sources: BTreeSet<PathBuf> = BTreeSet::new();
        for request in requests {
            // Checked as written first, so "..", case and Unicode tricks fail before any I/O.
            if let Some(reason) = policy.protection_of(&request.path, request.databases) {
                return Err(Error::Protected(request.path, reason));
            }
            let path = real_path(&request.path)?;
            if path.to_str().is_none() {
                return Err(Error::Unsupported(path, "name is not valid Unicode"));
            }
            if let Some(reason) = policy.protection_of(&path, request.databases) {
                return Err(Error::Protected(path, reason));
            }
            let level = request.level;
            if level == Level::Protected {
                return Err(Error::Protected(path, "protected by rule"));
            }
            // A short Windows name must not slip past the checks on the real one.
            if cfg!(windows)
                && std::fs::symlink_metadata(&path).is_ok_and(|m| !crate::scan::is_link(&m))
                && let Ok(long) = real_destination(&path.join("_"))
                && let Some(long) = long.parent()
                && let Some(reason) = policy.protection_of(long, request.databases)
            {
                return Err(Error::Protected(path, reason));
            }
            // Paths sort component-wise, so descendants follow their parent directly.
            let below = sources
                .range(path.clone()..)
                .next()
                .is_some_and(|p| p.starts_with(&path));
            if below || path.ancestors().any(|a| sources.contains(a)) {
                return Err(Error::Unsupported(path, "overlaps another item"));
            }
            if let Some(app) = policy.open_app(&request.apps) {
                return Err(Error::AppOpen(app));
            }
            let fingerprint = fingerprint(&path, policy, mounts, request.databases)?;
            let empty_dir = fingerprint.is_dir && fingerprint.entries == 0;
            let action = request.action;
            if action == Action::Delete && level != Level::Safe && !empty_dir {
                return Err(Error::Unsupported(path, "only safe items can be deleted"));
            }
            if matches!(action, Action::Move | Action::Copy) != request.destination.is_some() {
                return Err(Error::Unsupported(path, "moving needs a destination"));
            }
            if action == Action::Copy && fingerprint.is_dir {
                return Err(Error::Unsupported(path, "only files are copied"));
            }
            let destination = match request.destination {
                None => None,
                Some(to) => {
                    if let Some(reason) = policy.protection(&to) {
                        return Err(Error::Protected(to, reason));
                    }
                    let to = real_destination(&to)?;
                    if let Some(reason) = policy.protection(&to) {
                        return Err(Error::Protected(to, reason));
                    }
                    if to.starts_with(&path) || to.to_str().is_none() {
                        return Err(Error::Unsupported(to, "destination inside its source"));
                    }
                    Some(to)
                }
            };
            let keeper = request.keeper.map(|k| real_path(&k)).transpose()?;
            sources.insert(path.clone());
            items.push(Item {
                path,
                action,
                level,
                fingerprint,
                destination,
                keeper,
                apps: request.apps,
                databases: request.databases,
            });
        }
        let hash = Self::digest(&items, &[]);
        Ok(Self {
            items,
            commands: Vec::new(),
            hash,
        })
    }

    /// The same plan plus system actions; it gets a new hash to confirm.
    pub fn with_commands(mut self, commands: Vec<PlannedCommand>) -> Self {
        self.commands = commands;
        self.hash = Self::digest(&self.items, &self.commands);
        self
    }

    pub fn commands(&self) -> &[PlannedCommand] {
        &self.commands
    }

    fn digest(items: &[Item], commands: &[PlannedCommand]) -> String {
        let bytes = serde_json::to_vec(&(items, commands)).expect("plan items are serializable");
        blake3::hash(&bytes).to_hex().to_string()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.commands.is_empty()
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn hash(&self) -> &str {
        &self.hash
    }

    /// The person confirmed exactly these items.
    pub(crate) fn confirmed_by(&self, hash: &str) -> bool {
        hash == self.hash && Self::digest(&self.items, &self.commands) == self.hash
    }

    pub fn freed_bytes(&self) -> u64 {
        self.sum(Action::Delete)
    }

    pub fn quarantined_bytes(&self) -> u64 {
        self.sum(Action::Quarantine)
    }

    fn sum(&self, action: Action) -> u64 {
        let of_action = self.items.iter().filter(|i| i.action == action);
        of_action.map(|i| i.fingerprint.size).sum()
    }
}
