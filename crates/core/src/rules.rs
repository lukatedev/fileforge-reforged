use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::FileInfo;
use crate::files::glob_matches;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Conditions {
    pub older_than_days: Option<u64>,
    pub name_contains: Option<String>,
    pub name_matches: Option<String>,
    pub min_size_mb: Option<u64>,
    pub max_size_mb: Option<u64>,
    pub in_folder: Option<String>,
    pub category: Option<String>,
    /// `screenshot`, `meme` or `large`.
    pub tag: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub name: String,
    pub enabled: bool,
    pub when: Conditions,
    pub set_category: Option<String>,
    /// Folder inside the destination.
    pub move_to: Option<String>,
}

/// A folder name that stays inside the destination.
pub(crate) fn inside(folder: &str) -> Option<PathBuf> {
    let path = Path::new(folder);
    let plain = path.components().all(|c| matches!(c, Component::Normal(_)));
    (plain && !folder.is_empty()).then(|| path.to_path_buf())
}

impl Rule {
    pub fn matches(&self, file: &FileInfo) -> bool {
        let when = &self.when;
        // A rule without conditions would catch everything by accident.
        if !self.enabled || *when == Conditions::default() {
            return false;
        }
        let name = file.name().to_lowercase();
        let age = SystemTime::now()
            .duration_since(file.modified)
            .unwrap_or_default();
        let folder = file
            .path
            .parent()
            .map(|p| p.to_string_lossy().to_lowercase());
        let mb = 1024 * 1024;
        when.older_than_days
            .is_none_or(|d| age >= Duration::from_secs(d * 86_400))
            && when
                .name_contains
                .as_ref()
                .is_none_or(|n| name.contains(&n.to_lowercase()))
            && when
                .name_matches
                .as_ref()
                .is_none_or(|g| glob_matches(g, &name))
            && when.min_size_mb.is_none_or(|s| file.size >= s * mb)
            && when.max_size_mb.is_none_or(|s| file.size <= s * mb)
            && when.in_folder.as_ref().is_none_or(|f| {
                folder
                    .as_ref()
                    .is_some_and(|p| p.contains(&f.to_lowercase()))
            })
            && when
                .category
                .as_ref()
                .is_none_or(|c| c.eq_ignore_ascii_case(&file.category))
            && when.tag.as_deref().is_none_or(|t| match t {
                "screenshot" => file.tags.screenshot,
                "meme" => file.tags.meme,
                "large" => file.tags.large,
                _ => false,
            })
    }
}

/// The first matching rule decides the category and the folder.
pub(crate) fn folder_for(rules: &[Rule], file: &mut FileInfo) -> Option<PathBuf> {
    let rule = rules.iter().find(|r| r.matches(file));
    if let Some(category) = rule.and_then(|r| r.set_category.clone()) {
        file.category = category;
    }
    match rule.and_then(|r| r.move_to.as_deref()) {
        Some(folder) => inside(folder),
        None => inside(&file.category),
    }
}
