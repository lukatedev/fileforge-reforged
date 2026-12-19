use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::scan::{device, is_link};
use crate::{Error, Level, Policy, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    /// Gone for good. Only for regenerable content.
    Delete,
    Quarantine,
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
}

pub struct Request {
    pub path: PathBuf,
    pub action: Action,
    /// The level the catalog gave it; the policy can only make it stricter.
    pub level: Level,
}

/// Immutable once built: the hash covers every field of every item.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plan {
    items: Vec<Item>,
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

/// Walks a target and refuses it if anything inside is protected, mounted or elsewhere.
pub fn fingerprint(path: &Path, policy: &Policy, mounts: &[PathBuf]) -> Result<Fingerprint> {
    let io = |p: &Path, e| Error::Io(p.into(), e);
    let meta = std::fs::symlink_metadata(path).map_err(|e| io(path, e))?;
    if is_link(&meta) {
        return Err(Error::Unsupported(path.into(), "link"));
    }
    if !meta.is_dir() && !meta.is_file() {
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
            if let Some(reason) = policy.protection(&child) {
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
        for request in requests {
            // Checked as written first, so "..", case and Unicode tricks fail before any I/O.
            if let Some(reason) = policy.protection(&request.path) {
                return Err(Error::Protected(request.path, reason));
            }
            let path = real_path(&request.path)?;
            if path.to_str().is_none() {
                return Err(Error::Unsupported(path, "name is not valid Unicode"));
            }
            if let Some(reason) = policy.protection(&path) {
                return Err(Error::Protected(path, reason));
            }
            let level = request.level;
            if level == Level::Protected {
                return Err(Error::Protected(path, "protected by rule"));
            }
            if request.action == Action::Delete && level != Level::Safe {
                return Err(Error::Unsupported(path, "only safe items can be deleted"));
            }
            if items
                .iter()
                .any(|i| i.path.starts_with(&path) || path.starts_with(&i.path))
            {
                return Err(Error::Unsupported(path, "overlaps another item"));
            }
            let fingerprint = fingerprint(&path, policy, mounts)?;
            items.push(Item {
                path,
                action: request.action,
                level,
                fingerprint,
            });
        }
        let hash = Self::digest(&items);
        Ok(Self { items, hash })
    }

    fn digest(items: &[Item]) -> String {
        let bytes = serde_json::to_vec(items).expect("plan items are serializable");
        blake3::hash(&bytes).to_hex().to_string()
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn hash(&self) -> &str {
        &self.hash
    }

    /// The person confirmed exactly these items.
    pub(crate) fn confirmed_by(&self, hash: &str) -> bool {
        hash == self.hash && Self::digest(&self.items) == self.hash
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
