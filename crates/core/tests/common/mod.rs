#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use reforged_core::{Action, Journal, Level, Plan, Policy, Request};

/// A throwaway home folder plus the app data folder. Nothing outside is touched.
pub struct Box {
    _tmp: tempfile::TempDir,
    pub root: PathBuf,
    pub home: PathBuf,
    pub data: PathBuf,
    pub policy: Policy,
}

impl Box {
    pub fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let real = fs::canonicalize(tmp.path()).unwrap();
        let root = match real.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
            Some(short) => PathBuf::from(short),
            None => real,
        };
        let home = root.join("home");
        let data = root.join("data");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&data).unwrap();
        let policy = Policy::new(&home, std::slice::from_ref(&data));
        Self {
            _tmp: tmp,
            root,
            home,
            data,
            policy,
        }
    }

    pub fn file(&self, path: &str, content: &str) -> PathBuf {
        let path = self.home.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    pub fn journal(&self) -> Journal {
        Journal::open(&self.data).unwrap()
    }

    pub fn plan(&self, items: &[(&Path, Action)]) -> Plan {
        Plan::build(requests(items), &self.policy, &[]).unwrap()
    }
}

pub fn requests(items: &[(&Path, Action)]) -> Vec<Request> {
    items
        .iter()
        .map(|(path, action)| Request {
            path: path.to_path_buf(),
            action: *action,
            level: match action {
                Action::Delete => Level::Safe,
                _ => Level::Review,
            },
            destination: None,
            keeper: None,
            apps: Vec::new(),
            databases: false,
        })
        .collect()
}

/// A symlink on Unix, a junction on Windows (needs no privilege).
pub fn link_dir(target: &Path, link: &Path) {
    // mklink rejects forward slashes.
    let target: PathBuf = target.components().collect();
    let link: PathBuf = link.components().collect();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, &link).unwrap();
    #[cfg(windows)]
    {
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([&link, &target])
            .status()
            .unwrap();
        assert!(status.success());
    }
}
