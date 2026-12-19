use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

/// Ordered by caution: the maximum of two opinions is the safer one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Level {
    Safe,
    Review,
    Protected,
}

const SYSTEM_DIRS: &[&str] = &[
    "/bin",
    "/boot",
    "/dev",
    "/etc",
    "/lib",
    "/lib32",
    "/lib64",
    "/opt",
    "/proc",
    "/root",
    "/run",
    "/sbin",
    "/srv",
    "/sys",
    "/usr",
    "/var/lib",
    "/system",
    "/library",
    "/applications",
    "/private/etc",
    "/private/var/db",
    "c:/windows",
    "c:/program files",
    "c:/program files (x86)",
    "c:/programdata",
];
const PERSONAL_DIRS: &[&str] = &[
    "desktop",
    "documents",
    "downloads",
    "music",
    "pictures",
    "videos",
    "movies",
    "public",
    "templates",
];
/// Any path with one of these components is off limits.
const SECRET_DIRS: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".git",
    "keyrings",
    "keychains",
    ".password-store",
    ".aws",
    ".kube",
];
const SECRET_FILES: &[&str] = &[
    "logins.json",
    "key4.db",
    "login data",
    "web data",
    "places.sqlite",
    "cert9.db",
    "id_rsa",
    "id_ed25519",
];
const PROTECTED_EXTENSIONS: &[&str] = &[
    "kdbx", "key", "pem", "p12", "pfx", "gpg", "db", "sqlite", "sqlite3", "qcow2", "vmdk", "vdi",
    "vhd", "vhdx",
];

/// Lexically resolves `.` and `..` and folds case and Unicode form, for comparisons only.
pub fn normalize(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.strip_prefix("//?/").unwrap_or(&text);
    let mut parts: Vec<&str> = Vec::new();
    for part in text.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            // Windows ignores trailing dots and spaces.
            other => parts.push(other.trim_end_matches(['.', ' '])),
        }
    }
    let joined = parts.join("/");
    let rooted = if text.starts_with('/') {
        format!("/{joined}")
    } else {
        joined
    };
    rooted.nfc().flat_map(char::to_lowercase).collect()
}

fn within(path: &str, dir: &str) -> bool {
    path.strip_prefix(dir)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/') || dir.ends_with('/'))
}

type Processes = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

fn running_processes() -> Vec<String> {
    let mut system = sysinfo::System::new();
    system.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    system
        .processes()
        .values()
        .map(|p| p.name().to_string_lossy().into_owned())
        .collect()
}

#[derive(Clone)]
pub struct Policy {
    processes: Processes,
    home: String,
    exclusions: Vec<String>,
}

impl Policy {
    /// `exclusions` are user paths that no module may touch; include the app's own data here.
    pub fn new(home: &Path, exclusions: &[PathBuf]) -> Self {
        let real = |p: &Path| normalize(&std::fs::canonicalize(p).unwrap_or_else(|_| p.into()));
        Self {
            processes: Arc::new(running_processes),
            home: real(home),
            exclusions: exclusions.iter().map(|p| real(p)).collect(),
        }
    }

    /// Replaces the process list, for tests.
    pub fn with_processes(
        mut self,
        list: impl Fn() -> Vec<String> + Send + Sync + 'static,
    ) -> Self {
        self.processes = Arc::new(list);
        self
    }

    /// The first of `apps` that is running now.
    pub fn open_app(&self, apps: &[String]) -> Option<String> {
        if apps.is_empty() {
            return None;
        }
        let running: Vec<String> = (self.processes)()
            .iter()
            .map(|p| p.to_lowercase().trim_end_matches(".exe").to_string())
            .collect();
        apps.iter()
            .find(|a| running.contains(&a.to_lowercase()))
            .cloned()
    }

    /// Why this path may never be changed, if it may not.
    pub fn protection(&self, path: &Path) -> Option<&'static str> {
        self.protection_of(path, false)
    }

    /// `cache` lets a catalog rule remove the databases an application rebuilds on its own.
    pub(crate) fn protection_of(&self, path: &Path, cache: bool) -> Option<&'static str> {
        if !path.is_absolute() {
            return Some("relative path");
        }
        if path.components().any(|c| c == Component::ParentDir) {
            return Some("path with ..");
        }
        let p = normalize(path);
        // A Windows drive letter is part of the root, not a folder below it.
        let drive = usize::from(p.as_bytes().get(1) == Some(&b':'));
        if p.split('/').filter(|s| !s.is_empty()).count() < 2 + drive {
            return Some("filesystem root or top level folder");
        }
        if SYSTEM_DIRS.iter().any(|d| within(&p, d)) {
            return Some("system folder");
        }
        // The path is the home folder or one of its ancestors.
        if within(&self.home, &p) {
            return Some("home folder");
        }
        if self
            .exclusions
            .iter()
            .any(|e| within(&p, e) || within(e, &p))
        {
            return Some("excluded");
        }
        if let Some(rest) = p.strip_prefix(&self.home).and_then(|r| r.strip_prefix('/'))
            && PERSONAL_DIRS.contains(&rest)
        {
            return Some("personal folder");
        }
        if p.split('/').any(|s| SECRET_DIRS.contains(&s)) {
            return Some("keys or repository");
        }
        let name = p.rsplit('/').next().unwrap_or_default();
        if SECRET_FILES.contains(&name) {
            return Some("credentials or browser profile");
        }
        if name
            .rsplit_once('.')
            .is_some_and(|(_, e)| PROTECTED_EXTENSIONS.contains(&e) && !(cache && e == "db"))
        {
            return Some("keys, database or virtual machine");
        }
        None
    }

    /// Unknown things are never better than `Review`; only a catalog rule may say `Safe`.
    pub fn level(&self, path: &Path) -> Level {
        match self.protection(path) {
            Some(_) => Level::Protected,
            None => Level::Review,
        }
    }
}
