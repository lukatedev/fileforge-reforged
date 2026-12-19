use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use crate::{
    Cancel, Catalog, Error, FileInfo, Keep, Plan, Policy, Request, Result, Settings, collect,
    mount_points,
};

const PART: u64 = 64 * 1024;

#[derive(Clone, Debug)]
pub struct Group {
    pub size: u64,
    pub files: Vec<FileInfo>,
    /// The copy the person picked to keep, over the configured choice.
    pub chosen: Option<PathBuf>,
}

impl Group {
    pub fn keeper(&self, keep: Keep) -> &FileInfo {
        if let Some(file) = self
            .files
            .iter()
            .find(|f| Some(&f.path) == self.chosen.as_ref())
        {
            return file;
        }
        let by_date = |f: &&FileInfo| (f.modified, f.path.clone());
        let keeper = match keep {
            Keep::Newest => self.files.iter().max_by_key(by_date),
            Keep::Oldest => self.files.iter().min_by_key(by_date),
        };
        keeper.expect("a group has files")
    }

    pub fn reclaimable(&self) -> u64 {
        self.size * (self.files.len() as u64 - 1)
    }
}

/// Hash of the whole file, or of its first and last block.
fn hash(path: &Path, size: u64, whole: bool) -> std::io::Result<blake3::Hash> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    if whole || size <= 2 * PART {
        std::io::copy(&mut file, &mut hasher)?;
    } else {
        std::io::copy(&mut (&mut file).take(PART), &mut hasher)?;
        file.seek(SeekFrom::End(-(PART as i64)))?;
        std::io::copy(&mut file, &mut hasher)?;
    }
    Ok(hasher.finalize())
}

/// Splits files by a key, keeping only keys shared by two or more.
fn split<K: Ord>(files: Vec<FileInfo>, key: impl Fn(&FileInfo) -> Option<K>) -> Vec<Vec<FileInfo>> {
    let mut groups: BTreeMap<K, Vec<FileInfo>> = BTreeMap::new();
    for file in files {
        if let Some(k) = key(&file) {
            groups.entry(k).or_default().push(file);
        }
    }
    groups.into_values().filter(|g| g.len() > 1).collect()
}

/// Several names of one file free nothing when removed, so only one is listed.
fn without_hard_links(files: Vec<FileInfo>) -> Vec<FileInfo> {
    #[cfg(unix)]
    let id = |path: &Path| {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(path).ok().map(|m| (m.dev(), m.ino()))
    };
    #[cfg(not(unix))]
    let id = |path: &Path| same_file::Handle::from_path(path).ok();
    let mut seen = Vec::new();
    files
        .into_iter()
        .filter(|f| {
            let Some(id) = id(&f.path) else { return false };
            let new = !seen.contains(&id);
            if new {
                seen.push(id);
            }
            new
        })
        .collect()
}

#[derive(Default)]
pub struct DuplicateFinder {
    pub cancel: Cancel,
    /// Files hashed so far. A listener that went away is ignored.
    pub progress: Option<Sender<u64>>,
}

impl DuplicateFinder {
    pub fn find(&self, root: &Path, catalog: &Catalog, settings: &Settings) -> Result<Vec<Group>> {
        let (files, _) = collect(root, catalog, settings, &self.cancel)?;
        self.group(&files)
    }

    pub fn group(&self, files: &[FileInfo]) -> Result<Vec<Group>> {
        let mut hashed = 0;
        let mut groups = Vec::new();
        let by_size = split(files.to_vec(), |f| (f.size > 0).then_some(f.size));
        for same_size in by_size {
            if self.cancel.is_cancelled() {
                break;
            }
            let digest =
                |f: &FileInfo, whole| hash(&f.path, f.size, whole).ok().map(|h| *h.as_bytes());
            for similar in split(same_size, |f| digest(f, false)) {
                for equal in split(similar, |f| digest(f, true)) {
                    hashed += equal.len() as u64;
                    if let Some(progress) = &self.progress {
                        let _ = progress.send(hashed);
                    }
                    let files = without_hard_links(equal);
                    if files.len() > 1 {
                        groups.push(Group {
                            chosen: None,
                            size: files[0].size,
                            files,
                        });
                    }
                }
            }
        }
        groups.sort_by_key(|g| std::cmp::Reverse(g.reclaimable()));
        Ok(groups)
    }
}

/// Keeps one file of each group, chosen by the saved settings. Bytes are compared again on apply.
pub fn resolve(groups: &[Group], settings: &Settings, policy: &Policy) -> Result<Plan> {
    let folder = match (settings.move_duplicates, &settings.duplicates_folder) {
        (false, _) => None,
        (true, Some(folder)) => Some(folder.clone()),
        (true, None) => {
            return Err(Error::Unsupported(
                PathBuf::new(),
                "choose a folder for the duplicates",
            ));
        }
    };
    let mut requests = Vec::new();
    let mut taken = std::collections::HashSet::new();
    for group in groups {
        let keeper = group.keeper(settings.keep).path.clone();
        for file in group.files.iter().filter(|f| f.path != keeper) {
            let mut request = match &folder {
                None => Request::quarantine(&file.path),
                Some(folder) => {
                    let mut to = folder.join(file.name());
                    let mut n = 1;
                    while to.exists() || !taken.insert(to.clone()) {
                        to = folder.join(format!("{n}_{}", file.name()));
                        n += 1;
                    }
                    Request::move_to(&file.path, to)
                }
            };
            request.keeper = Some(keeper.clone());
            requests.push(request);
        }
    }
    Plan::build(requests, policy, &mount_points())
}
