use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use jwalk::{Parallelism, WalkDirGeneric};

#[derive(Clone, Default, Debug)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Default)]
pub struct ScanOptions {
    /// Folders that are never entered, such as mount points below the root.
    pub skip: Vec<PathBuf>,
    pub cancel: Cancel,
    /// How many of the largest files to keep.
    pub largest: usize,
}

#[derive(Debug, Default)]
pub struct Child {
    pub size: u64,
    pub files: u64,
}

#[derive(Debug)]
pub struct ScanError {
    pub path: PathBuf,
    pub message: String,
}

#[derive(Debug, Default)]
pub struct Summary {
    pub files: u64,
    pub size: u64,
    /// Totals per direct child of the root.
    pub children: BTreeMap<PathBuf, Child>,
    /// Biggest first.
    pub largest: Vec<(u64, PathBuf)>,
    pub errors: Vec<ScanError>,
    pub cancelled: bool,
}

#[cfg(unix)]
pub(crate) fn device(meta: &std::fs::Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::dev(meta)
}

#[cfg(not(unix))]
pub(crate) fn device(_: &std::fs::Metadata) -> u64 {
    0
}

/// Symlinks and, on Windows, junctions and every other reparse point.
pub(crate) fn is_link(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        const REPARSE_POINT: u32 = 0x400;
        if std::os::windows::fs::MetadataExt::file_attributes(meta) & REPARSE_POINT != 0 {
            return true;
        }
    }
    meta.is_symlink()
}

/// Mounted folders, including bind mounts that share a device with their parent.
#[cfg(not(target_os = "linux"))]
pub fn mount_points() -> Vec<PathBuf> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    disks
        .iter()
        .map(|d| d.mount_point().to_path_buf())
        .collect()
}

/// Mounted folders, including bind mounts that share a device with their parent.
#[cfg(target_os = "linux")]
pub fn mount_points() -> Vec<PathBuf> {
    let Ok(table) = std::fs::read_to_string("/proc/self/mountinfo") else {
        return Vec::new();
    };
    table
        .lines()
        .filter_map(|line| line.split(' ').nth(4))
        .map(|p| PathBuf::from(p.replace("\\040", " ").replace("\\011", "\t")))
        .collect()
}

/// Streams the tree under `root` without following links or leaving its device.
pub fn scan(root: &Path, options: &ScanOptions) -> crate::Result<Summary> {
    walk(root, options, &mut |_, _| {})
}

/// `scan` that also hands every file to `visit`.
pub fn walk(
    root: &Path,
    options: &ScanOptions,
    visit: &mut dyn FnMut(&Path, &std::fs::Metadata),
) -> crate::Result<Summary> {
    let meta = std::fs::metadata(root).map_err(|e| crate::Error::Io(root.into(), e))?;
    let root_device = device(&meta);
    let mut skip: HashSet<PathBuf> = options.skip.iter().cloned().collect();
    skip.extend(["/proc", "/sys", "/dev", "/run"].map(PathBuf::from));
    skip.remove(root);
    let cancel = options.cancel.clone();

    let walk = WalkDirGeneric::<((), ())>::new(root)
        .skip_hidden(false)
        .follow_links(false)
        // A bounded pool keeps memory flat on huge trees.
        .parallelism(Parallelism::RayonNewPool(4))
        .process_read_dir(move |_, _, _, children| {
            if cancel.is_cancelled() {
                children.clear();
                return;
            }
            for entry in children.iter_mut().flatten() {
                if !entry.file_type.is_dir() {
                    continue;
                }
                let path = entry.path();
                let leaves = skip.contains(&path)
                    || std::fs::symlink_metadata(&path)
                        .is_ok_and(|m| is_link(&m) || device(&m) != root_device);
                if leaves {
                    entry.read_children = None;
                }
            }
        });

    let mut summary = Summary::default();
    let mut largest = BinaryHeap::new();
    for entry in walk {
        if options.cancel.is_cancelled() {
            summary.cancelled = true;
            break;
        }
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                let path = e.path().unwrap_or(root).to_path_buf();
                summary.errors.push(ScanError {
                    path,
                    message: e.to_string(),
                });
                continue;
            }
        };
        if let Some(e) = entry.read_children.as_ref().and_then(|c| c.error()) {
            summary.errors.push(ScanError {
                path: entry.path(),
                message: e.to_string(),
            });
        }
        if entry.depth == 0 {
            continue;
        }
        let path = entry.path();
        let child = path
            .strip_prefix(root)
            .ok()
            .and_then(|rest| rest.components().next())
            .map(|first| root.join(first));
        let Some(child) = child else { continue };
        let totals = summary.children.entry(child).or_default();
        if !entry.file_type.is_file() {
            continue;
        }
        let size = match std::fs::symlink_metadata(&path) {
            Ok(m) => {
                visit(&path, &m);
                m.len()
            }
            Err(e) => {
                summary.errors.push(ScanError {
                    path,
                    message: e.to_string(),
                });
                continue;
            }
        };
        totals.size += size;
        totals.files += 1;
        summary.size += size;
        summary.files += 1;
        largest.push(Reverse((size, path)));
        if largest.len() > options.largest {
            largest.pop();
        }
    }
    summary.cancelled = options.cancel.is_cancelled();
    summary.largest = largest
        .into_sorted_vec()
        .into_iter()
        .map(|Reverse(f)| f)
        .collect();
    Ok(summary)
}
