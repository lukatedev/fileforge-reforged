use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use glob::{MatchOptions, Pattern};
use serde::{Deserialize, Serialize};

use crate::{
    Cancel, Error, Result, ScanError, ScanOptions, Settings, mount_points, normalize, walk,
};

const BUILTIN: &str = include_str!("../../../catalog/extensions.toml");
pub const OTHERS: &str = "Others";

/// Extension to category.
pub struct Catalog {
    lookup: HashMap<String, String>,
    pub categories: Vec<String>,
}

impl Catalog {
    pub fn builtin() -> Self {
        Self::parse(BUILTIN).expect("built-in catalog is valid")
    }

    /// An extension may belong to one category only.
    pub fn parse(text: &str) -> std::result::Result<Self, String> {
        let table: BTreeMap<String, Vec<String>> =
            toml::from_str(text).map_err(|e| e.to_string())?;
        let mut lookup = HashMap::new();
        for (category, extensions) in &table {
            for extension in extensions {
                if lookup
                    .insert(extension.to_lowercase(), category.clone())
                    .is_some()
                {
                    return Err(format!("duplicate extension: {extension}"));
                }
            }
        }
        let mut categories: Vec<String> = table.into_keys().collect();
        if !categories.iter().any(|c| c == OTHERS) {
            categories.push(OTHERS.into());
        }
        Ok(Self { lookup, categories })
    }

    pub fn extensions(&self) -> usize {
        self.lookup.len()
    }

    pub fn classify(&self, path: &Path) -> &str {
        let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase());
        extension
            .and_then(|e| self.lookup.get(&e))
            .map_or(OTHERS, String::as_str)
    }
}

/// The one list of things every module leaves alone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Exclusions {
    /// Folder names, anywhere.
    pub folders: Vec<String>,
    /// File name globs.
    pub patterns: Vec<String>,
    /// Exact folders or files, chosen by the person.
    pub paths: Vec<PathBuf>,
}

impl Default for Exclusions {
    fn default() -> Self {
        let text = |list: &[&str]| list.iter().map(|s| s.to_string()).collect();
        Self {
            folders: text(&[
                "node_modules",
                ".git",
                ".svn",
                "__pycache__",
                ".venv",
                "venv",
                "$RECYCLE.BIN",
                "System Volume Information",
                ".fileforge-quarantine",
            ]),
            patterns: text(&[
                "thumbs.db",
                ".ds_store",
                "desktop.ini",
                "*.tmp",
                "*.temp",
                "*.crdownload",
                "*.part",
                "*.lock",
                "*.fileforge-partial",
            ]),
            paths: Vec::new(),
        }
    }
}

pub(crate) fn glob_matches(pattern: &str, name: &str) -> bool {
    let options = MatchOptions {
        case_sensitive: false,
        ..Default::default()
    };
    Pattern::new(pattern).is_ok_and(|p| p.matches_with(name, options))
}

impl Exclusions {
    /// `below` is the folder being worked on; only names under it are compared.
    pub fn matches(&self, below: &Path, path: &Path) -> bool {
        let inside = path.strip_prefix(below).unwrap_or(path);
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let in_folder = inside.parent().is_some_and(|p| {
            p.components().any(|c| {
                let part = c.as_os_str().to_string_lossy();
                self.folders.iter().any(|f| f.eq_ignore_ascii_case(&part))
            })
        });
        let full = normalize(path);
        in_folder
            || self.patterns.iter().any(|p| glob_matches(p, &name))
            || self.paths.iter().any(|p| {
                let p = normalize(p);
                full.strip_prefix(&p)
                    .is_some_and(|r| r.is_empty() || r.starts_with('/'))
            })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tags {
    pub screenshot: bool,
    pub meme: bool,
    pub large: bool,
}

#[derive(Clone, Debug)]
pub struct FileInfo {
    pub path: PathBuf,
    pub size: u64,
    pub modified: SystemTime,
    pub category: String,
    pub tags: Tags,
}

impl FileInfo {
    pub fn new(
        path: &Path,
        meta: &std::fs::Metadata,
        catalog: &Catalog,
        settings: &Settings,
    ) -> Self {
        let mut info = Self {
            path: path.to_path_buf(),
            size: meta.len(),
            modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            category: catalog.classify(path).to_string(),
            tags: Tags::default(),
        };
        info.tags = settings.tags(&info);
        info
    }

    pub fn name(&self) -> String {
        self.path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
}

#[derive(Default)]
pub struct Filter {
    pub name: Option<String>,
    pub glob: Option<String>,
    pub extension: Option<String>,
    pub category: Option<String>,
    pub min_size: Option<u64>,
    pub max_size: Option<u64>,
    pub after: Option<SystemTime>,
    pub before: Option<SystemTime>,
    pub screenshot: Option<bool>,
    pub meme: Option<bool>,
    pub large: Option<bool>,
}

impl Filter {
    pub fn matches(&self, file: &FileInfo) -> bool {
        let name = file.name().to_lowercase();
        let extension = file
            .path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase());
        self.name
            .as_ref()
            .is_none_or(|n| name.contains(&n.to_lowercase()))
            && self.glob.as_ref().is_none_or(|g| glob_matches(g, &name))
            && self.extension.as_ref().is_none_or(|e| {
                extension.as_deref() == Some(e.trim_start_matches('.').to_lowercase().as_str())
            })
            && self
                .category
                .as_ref()
                .is_none_or(|c| c.eq_ignore_ascii_case(&file.category))
            && self.min_size.is_none_or(|s| file.size >= s)
            && self.max_size.is_none_or(|s| file.size <= s)
            && self.after.is_none_or(|t| file.modified >= t)
            && self.before.is_none_or(|t| file.modified <= t)
            && self.screenshot.is_none_or(|v| file.tags.screenshot == v)
            && self.meme.is_none_or(|v| file.tags.meme == v)
            && self.large.is_none_or(|v| file.tags.large == v)
    }
}

/// The files under `root` that may be worked on. Repositories are left whole.
pub fn collect(
    root: &Path,
    catalog: &Catalog,
    settings: &Settings,
    cancel: &Cancel,
) -> Result<(Vec<FileInfo>, Vec<ScanError>)> {
    let root = std::fs::canonicalize(root).map_err(|e| Error::Io(root.into(), e))?;
    let root = match root.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(short) => PathBuf::from(short),
        None => root,
    };
    let options = ScanOptions {
        skip: mount_points(),
        cancel: cancel.clone(),
        largest: 0,
    };
    let mut files = Vec::new();
    let mut repositories = HashSet::new();
    let summary = walk(&root, &options, &mut |path, meta| {
        let git = path
            .ancestors()
            .find(|a| a.file_name().is_some_and(|n| n == ".git"));
        if let Some(repository) = git.and_then(Path::parent) {
            repositories.insert(repository.to_path_buf());
        } else if !settings.exclusions.matches(&root, path) {
            files.push(FileInfo::new(path, meta, catalog, settings));
        }
    })?;
    files.retain(|f| !f.path.ancestors().any(|a| repositories.contains(a)));
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok((files, summary.errors))
}
