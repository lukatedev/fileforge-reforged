use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use glob::{MatchOptions, Pattern};
use serde::Deserialize;

use crate::{Level, Policy, Request, fingerprint};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Linux,
    Windows,
    Mac,
}

impl Os {
    pub const ALL: [Os; 3] = [Os::Linux, Os::Windows, Os::Mac];

    pub fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Mac
        } else {
            Os::Linux
        }
    }
}

/// Where the places named by the rules are. Tests point everything into a temp folder.
#[derive(Clone, Debug)]
pub struct Env {
    pub home: PathBuf,
    pub temp: PathBuf,
    pub local: PathBuf,
    pub roaming: PathBuf,
    pub windir: PathBuf,
    /// Prefixed to absolute rule paths.
    pub root: PathBuf,
}

impl Env {
    pub fn system(home: &Path) -> Self {
        let var =
            |name: &str, default: PathBuf| std::env::var_os(name).map_or(default, PathBuf::from);
        Self {
            home: home.into(),
            temp: std::env::temp_dir(),
            local: var("LOCALAPPDATA", home.join("AppData/Local")),
            roaming: var("APPDATA", home.join("AppData/Roaming")),
            windir: var("SystemRoot", "C:/Windows".into()),
            root: "/".into(),
        }
    }

    /// Every place inside `root`.
    pub fn under(root: &Path) -> Self {
        let home = root.join("home/user");
        Self {
            temp: root.join("temp"),
            local: home.join("AppData/Local"),
            roaming: home.join("AppData/Roaming"),
            windir: root.join("windows"),
            home,
            root: root.into(),
        }
    }

    fn places(&self) -> [(&'static str, &Path); 6] {
        [
            ("~/", &self.home),
            ("{temp}/", &self.temp),
            ("{local}/", &self.local),
            ("{roaming}/", &self.roaming),
            ("{windir}/", &self.windir),
            ("/", &self.root),
        ]
    }

    /// Splits a rule path into its real base folder and the pattern below it.
    fn split<'a>(&self, path: &'a str) -> Option<(&Path, &'a str)> {
        if path == "~" {
            return Some((&self.home, ""));
        }
        self.places()
            .into_iter()
            .find_map(|(prefix, base)| Some((base, path.strip_prefix(prefix)?)))
    }

    pub fn expand(&self, path: &str) -> Option<PathBuf> {
        let (base, rest) = self.split(path)?;
        let mut out = base.to_path_buf();
        out.extend(rest.split('/').filter(|p| !p.is_empty()));
        Some(out)
    }

    fn matches(&self, pattern: &str) -> Vec<PathBuf> {
        let Some((base, rest)) = self.split(pattern) else {
            return Vec::new();
        };
        // Brackets in a real folder name are not pattern syntax.
        let full = format!(
            "{}/{rest}",
            Pattern::escape(&base.to_string_lossy()).trim_end_matches('/')
        );
        let options = MatchOptions {
            require_literal_leading_dot: false,
            ..Default::default()
        };
        glob::glob_with(&full, options)
            .into_iter()
            .flatten()
            .flatten()
            .collect()
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Text {
    pub title: String,
    pub explain: String,
    #[serde(default)]
    pub regenerate: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    #[default]
    Path,
    /// Only symlinks whose target is gone.
    BrokenLink,
    /// Only folders that no installed program's name matches.
    Orphan,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Rule {
    pub id: String,
    pub area: String,
    level: String,
    #[serde(default)]
    pub paths: Vec<String>,
    /// A folder name searched below `under`, kept only next to `marker`.
    pub find: Option<String>,
    pub marker: Option<String>,
    #[serde(default)]
    pub under: Vec<String>,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub apps: Vec<String>,
    pub older_than_days: Option<u64>,
    #[serde(default)]
    pub databases: bool,
    pub source: Option<String>,
    pub example: String,
    pub counter: String,
    pub en: Text,
    pub es: Text,
}

impl Rule {
    /// Anything not plainly safe is up to the person.
    pub fn level(&self) -> Level {
        match self.level.as_str() {
            "safe" => Level::Safe,
            _ => Level::Review,
        }
    }
}

#[derive(Deserialize)]
struct File {
    rule: Vec<Rule>,
}

/// The cleanup rules of one system.
pub fn rules(os: Os) -> Vec<Rule> {
    let text = match os {
        Os::Linux => include_str!("../../../catalog/linux.toml"),
        Os::Windows => include_str!("../../../catalog/windows.toml"),
        Os::Mac => include_str!("../../../catalog/macos.toml"),
    };
    toml::from_str::<File>(text)
        .expect("built-in catalog is valid")
        .rule
}

#[derive(Debug, Deserialize)]
pub struct CommandText {
    pub en: Text,
    pub es: Text,
}

pub fn command_texts() -> BTreeMap<String, CommandText> {
    toml::from_str(include_str!("../../../catalog/commands.toml"))
        .expect("built-in texts are valid")
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub rule: String,
    pub area: String,
    pub path: PathBuf,
    pub size: u64,
    pub entries: u64,
    pub level: Level,
    /// Why it cannot be touched.
    pub reason: Option<String>,
    /// The application to close first.
    pub blocked_by: Option<String>,
    pub apps: Vec<String>,
    pub databases: bool,
}

impl Finding {
    /// Safe caches are deleted; everything else goes to quarantine.
    pub fn request(&self) -> Option<Request> {
        let mut request = match self.level {
            Level::Safe => Request::delete(&self.path),
            Level::Review => Request::quarantine(&self.path),
            Level::Protected => return None,
        };
        request.apps = self.apps.clone();
        request.databases = self.databases;
        Some(request)
    }
}

const DEPTH: usize = 6;

/// Folders called `name` next to `marker`, not looking into hidden or found folders.
fn search(dir: &Path, name: &str, marker: &str, depth: usize, found: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    for entry in entries.filter(|e| e.file_type().is_ok_and(|t| t.is_dir())) {
        let child = entry.file_name();
        let child = child.to_string_lossy();
        if child == name {
            if dir.join(marker).is_file() {
                found.push(entry.path());
            }
        } else if depth < DEPTH && !child.starts_with('.') && child != "node_modules" {
            search(&entry.path(), name, marker, depth + 1, found);
        }
    }
}

fn plain(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Errs on the side of "installed": any overlap of names counts.
fn installed_has(installed: &[String], folder: &str) -> bool {
    let folder = plain(folder);
    folder.len() < 3
        || installed
            .iter()
            .map(|p| plain(p))
            .any(|p| p.len() >= 3 && (p.contains(&folder) || folder.contains(&p)))
}

/// Only the person's own files are offered from shared temporary folders.
fn owned(path: &Path, env: &Env) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let uid = |p: &Path| std::fs::symlink_metadata(p).map(|m| m.uid()).ok();
        uid(path) == uid(&env.home)
    }
    #[cfg(not(unix))]
    {
        let _ = (path, env);
        true
    }
}

pub struct Detection<'a> {
    pub env: &'a Env,
    pub policy: &'a Policy,
    pub mounts: &'a [PathBuf],
    /// Names of installed programs; empty means unknown, and orphan rules are skipped.
    pub installed: &'a [String],
}

impl Detection<'_> {
    /// Read-only: what the rules find, each path claimed by the first rule that matches it.
    pub fn run(&self, rules: &[Rule]) -> Vec<Finding> {
        let mut findings: Vec<Finding> = Vec::new();
        for rule in rules {
            for path in self.candidates(rule) {
                let claimed = findings
                    .iter()
                    .any(|f| f.path.starts_with(&path) || path.starts_with(&f.path));
                if !claimed && let Some(finding) = self.inspect(rule, path) {
                    findings.push(finding);
                }
            }
        }
        findings
    }

    fn candidates(&self, rule: &Rule) -> Vec<PathBuf> {
        let mut found = Vec::new();
        if let (Some(name), Some(marker)) = (&rule.find, &rule.marker) {
            for base in rule.under.iter().filter_map(|u| self.env.expand(u)) {
                search(&base, name, marker, 0, &mut found);
            }
        }
        for pattern in &rule.paths {
            found.extend(self.env.matches(pattern));
        }
        found
    }

    fn inspect(&self, rule: &Rule, path: PathBuf) -> Option<Finding> {
        let meta = std::fs::symlink_metadata(&path).ok()?;
        match rule.kind {
            Kind::BrokenLink if !meta.is_symlink() || std::fs::metadata(&path).is_ok() => {
                return None;
            }
            Kind::Orphan => {
                let name = path.file_name()?.to_string_lossy().into_owned();
                if self.installed.is_empty()
                    || !meta.is_dir()
                    || installed_has(self.installed, &name)
                {
                    return None;
                }
            }
            Kind::Path if meta.is_symlink() => return None,
            _ => {}
        }
        if rule.area == "temp" && !owned(&path, self.env) {
            return None;
        }
        let print = fingerprint(&path, self.policy, self.mounts, rule.databases);
        if let (Some(days), Ok(print)) = (rule.older_than_days, &print) {
            let limit = SystemTime::now() - Duration::from_secs(days * 86_400);
            let limit = limit
                .duration_since(SystemTime::UNIX_EPOCH)
                .ok()?
                .as_nanos() as i64;
            if print.modified > limit {
                return None;
            }
        }
        let protection = self.policy.protection_of(&path, rule.databases);
        let (level, reason) = match (&print, protection) {
            (_, Some(reason)) => (Level::Protected, Some(reason.to_string())),
            (Err(e), None) => (Level::Protected, Some(e.to_string())),
            (Ok(_), None) => (rule.level(), None),
        };
        let (size, entries) = print.map_or((0, 0), |p| (p.size, p.entries));
        Some(Finding {
            rule: rule.id.clone(),
            area: rule.area.clone(),
            blocked_by: self.policy.open_app(&rule.apps),
            apps: rule.apps.clone(),
            databases: rule.databases,
            path,
            size,
            entries,
            level,
            reason,
        })
    }
}
