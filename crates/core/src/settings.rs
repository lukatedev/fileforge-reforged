use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Error, Exclusions, FileInfo, Result, Tags};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Move,
    Copy,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Conflicts {
    #[default]
    Rename,
    Skip,
    /// The old file goes to quarantine first.
    Overwrite,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Keep {
    #[default]
    Newest,
    Oldest,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    En,
    Es,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Watch {
    pub folder: PathBuf,
    pub destination: PathBuf,
    pub recursive: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mode: Mode,
    pub conflicts: Conflicts,
    pub keep: Keep,
    /// Where duplicates are moved; without it they go to quarantine.
    pub duplicates_folder: Option<PathBuf>,
    pub move_duplicates: bool,
    /// Category to the size from which a file counts as large, in MB.
    pub large_mb: BTreeMap<String, u64>,
    /// Name fragments that mark screenshots and memes; empty turns the tag off.
    pub screenshot_names: Vec<String>,
    pub meme_names: Vec<String>,
    pub exclusions: Exclusions,
    pub watches: Vec<Watch>,
    pub recent: Vec<PathBuf>,
    pub language: Language,
    pub theme: Theme,
    pub notifications: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let text = |list: &[&str]| list.iter().map(|s| s.to_string()).collect();
        let large = [
            ("Documents", 100),
            ("Images", 500),
            ("Videos", 1000),
            ("Audio", 200),
            ("Archives", 2000),
        ];
        Self {
            mode: Mode::default(),
            conflicts: Conflicts::default(),
            keep: Keep::default(),
            duplicates_folder: None,
            move_duplicates: false,
            large_mb: large.iter().map(|(c, mb)| (c.to_string(), *mb)).collect(),
            screenshot_names: text(&["screenshot", "captura", "pantalla", "screen shot"]),
            meme_names: text(&["meme", "funny", "lol", "wtf", "lmao"]),
            exclusions: Exclusions::default(),
            watches: Vec::new(),
            recent: Vec::new(),
            language: Language::default(),
            theme: Theme::default(),
            notifications: true,
        }
    }
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let bytes = std::fs::read(path).map_err(|e| Error::Io(path.into(), e))?;
    serde_json::from_slice(&bytes).map_err(|e| Error::Io(path.into(), e.into()))
}

/// Replaces the file in one step, so an interruption leaves the old or the new one.
fn write<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let io = |e| Error::Io(path.into(), e);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io)?;
    }
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| io(e.into()))?;
    let part = path.with_extension("new");
    std::fs::write(&part, bytes).map_err(io)?;
    std::fs::rename(&part, path).map_err(io)
}

impl Settings {
    /// Missing file means initial values.
    pub fn load(path: &Path) -> Result<Self> {
        match path.exists() {
            true => read(path),
            false => Ok(Self::default()),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        write(path, self)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn remember(&mut self, folder: &Path) {
        self.recent.retain(|p| p != folder);
        self.recent.insert(0, folder.into());
        self.recent.truncate(10);
    }

    pub fn tags(&self, file: &FileInfo) -> Tags {
        let name = file.name().to_lowercase();
        let image = file.category == "Images";
        let named =
            |list: &[String]| image && list.iter().any(|p| name.contains(&p.to_lowercase()));
        Tags {
            screenshot: named(&self.screenshot_names),
            meme: named(&self.meme_names),
            large: self
                .large_mb
                .get(&file.category)
                .is_some_and(|mb| file.size >= mb * 1024 * 1024),
        }
    }
}

/// Named copies of the settings.
pub struct Profiles {
    dir: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct Profile {
    name: String,
    settings: Settings,
}

impl Profiles {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// The name never reaches the file system as written.
    fn file(&self, name: &str) -> PathBuf {
        let slug: String = name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .take(60)
            .collect();
        self.dir.join(format!("{slug}.json"))
    }

    pub fn save(&self, name: &str, settings: &Settings) -> Result<()> {
        write(
            &self.file(name),
            &Profile {
                name: name.into(),
                settings: settings.clone(),
            },
        )
    }

    pub fn load(&self, name: &str) -> Result<Settings> {
        Ok(read::<Profile>(&self.file(name))?.settings)
    }

    pub fn list(&self) -> Vec<String> {
        let entries = std::fs::read_dir(&self.dir).into_iter().flatten().flatten();
        let mut names: Vec<String> = entries
            .filter_map(|e| read::<Profile>(&e.path()).ok())
            .map(|p| p.name)
            .collect();
        names.sort();
        names
    }

    pub fn delete(&self, name: &str) -> Result<()> {
        let file = self.file(name);
        std::fs::remove_file(&file).map_err(|e| Error::Io(file, e))
    }

    /// Never replaces an existing file.
    pub fn export(&self, name: &str, to: &Path) -> Result<()> {
        let io = |e| Error::Io(to.into(), e);
        let profile = read::<Profile>(&self.file(name))?;
        let bytes = serde_json::to_vec_pretty(&profile).map_err(|e| io(e.into()))?;
        let mut file = std::fs::File::create_new(to).map_err(io)?;
        std::io::Write::write_all(&mut file, &bytes).map_err(io)
    }

    /// Returns the name of the imported profile.
    pub fn import(&self, from: &Path) -> Result<String> {
        let mut profile: Profile = read(from)?;
        // A file from someone else must not make anything move on its own.
        profile.settings.watches.clear();
        profile.settings.duplicates_folder = None;
        profile.settings.move_duplicates = false;
        self.save(&profile.name, &profile.settings)?;
        Ok(profile.name)
    }
}
