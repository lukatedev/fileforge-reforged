use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::apply::{exists, same_content};
use crate::rules::folder_for;
use crate::{
    Cancel, Catalog, Conflicts, DuplicateFinder, Error, FileInfo, Journal, Mode, Plan, Policy,
    Report, Request, Result, Rule, Settings, State, apply, collect, mount_points, restore,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Organize {
    pub source: PathBuf,
    pub destination: PathBuf,
    /// Also take care of duplicates on the way.
    pub auto: bool,
}

pub struct Preview {
    pub plan: Plan,
    pub skipped: Vec<(PathBuf, String)>,
}

fn verbatim_free(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(short) => PathBuf::from(short),
        None => path,
    }
}

/// The canonical form of a folder that may not exist yet.
pub(crate) fn resolved(path: &Path) -> PathBuf {
    let existing = path.ancestors().find(|a| a.exists()).unwrap_or(path);
    let rest = path.strip_prefix(existing).unwrap_or(Path::new(""));
    let real = std::fs::canonicalize(existing).map(verbatim_free);
    let mut real = real.unwrap_or_else(|_| existing.into());
    if !rest.as_os_str().is_empty() {
        real.push(rest);
    }
    real
}

fn numbered(path: &Path, n: u32) -> PathBuf {
    let mut name = path.file_stem().unwrap_or_default().to_os_string();
    name.push(format!("_{n}"));
    if let Some(extension) = path.extension() {
        name.push(".");
        name.push(extension);
    }
    path.with_file_name(name)
}

/// What organizing would do. Nothing is changed.
pub fn preview(
    request: &Organize,
    catalog: &Catalog,
    settings: &Settings,
    rules: &[Rule],
    policy: &Policy,
    cancel: &Cancel,
) -> Result<Preview> {
    let source = resolved(&request.source);
    let destination = resolved(&request.destination);
    let (mut files, errors) = collect(&source, catalog, settings, cancel)?;
    // What was already organized into a separate folder is not organized again.
    if destination != source {
        files.retain(|f| !f.path.starts_with(&destination));
    }
    let skipped = errors.into_iter().map(|e| (e.path, e.message)).collect();
    plan_files(
        files,
        &destination,
        request.auto,
        settings,
        rules,
        policy,
        skipped,
    )
}

pub(crate) fn plan_files(
    mut files: Vec<FileInfo>,
    destination: &Path,
    auto: bool,
    settings: &Settings,
    rules: &[Rule],
    policy: &Policy,
    mut skipped: Vec<(PathBuf, String)>,
) -> Result<Preview> {
    files.retain(|f| match policy.protection(&f.path) {
        Some(reason) => {
            skipped.push((f.path.clone(), reason.into()));
            false
        }
        None => true,
    });
    let mut requests = Vec::new();
    if auto {
        // Extra copies leave the list; in copy mode the originals are not touched at all.
        let groups = DuplicateFinder::default().group(&files)?;
        let mut extra = HashSet::new();
        for group in groups {
            let keeper = group.keeper(settings.keep).path.clone();
            for file in group.files.iter().filter(|f| f.path != keeper) {
                extra.insert(file.path.clone());
                if settings.mode == Mode::Move {
                    let mut request = Request::quarantine(&file.path);
                    request.keeper = Some(keeper.clone());
                    requests.push(request);
                }
            }
        }
        files.retain(|f| !extra.contains(&f.path));
    }

    let sources: HashSet<PathBuf> = files.iter().map(|f| f.path.clone()).collect();
    let mut taken = HashSet::new();
    'files: for mut file in files {
        let Some(folder) = folder_for(rules, &mut file) else {
            skipped.push((file.path, "the rule's folder leaves the destination".into()));
            continue;
        };
        let folder = destination.join(folder);
        if file.path.parent() == Some(folder.as_path()) {
            continue;
        }
        let Some(name) = file.path.file_name() else {
            continue;
        };
        let wanted = folder.join(name);
        if let Some(reason) = policy.protection(&wanted) {
            skipped.push((file.path, reason.into()));
            continue;
        }
        let mut target = wanted.clone();
        let mut replace = false;
        for n in 1.. {
            let reserved = taken.contains(&target);
            if !reserved && !exists(&target) {
                break;
            }
            // Already there with the same content: nothing to do.
            if !reserved && same_content(&target, &file.path).unwrap_or(false) {
                skipped.push((file.path, "already there".into()));
                continue 'files;
            }
            match settings.conflicts {
                Conflicts::Skip => {
                    skipped.push((file.path, "name is taken".into()));
                    continue 'files;
                }
                Conflicts::Overwrite
                    if !reserved
                        && !sources.contains(&target)
                        && target.is_file()
                        && policy.protection(&target).is_none() =>
                {
                    replace = true;
                    break;
                }
                _ => target = numbered(&wanted, n),
            }
        }
        if replace {
            requests.push(Request::quarantine(&target));
        }
        taken.insert(target.clone());
        requests.push(match settings.mode {
            Mode::Move => Request::move_to(file.path, target),
            Mode::Copy => Request::copy_to(file.path, target),
        });
    }
    let plan = Plan::build(requests, policy, &mount_points())?;
    Ok(Preview { plan, skipped })
}

/// Holds the preview being looked at; changing the request throws it away.
#[derive(Default)]
pub struct Organizer {
    pending: Option<(Organize, Plan)>,
}

impl Organizer {
    pub fn hold(&mut self, request: Organize, plan: Plan) {
        self.pending = Some((request, plan));
    }

    /// `request` is what the person currently sees selected.
    pub fn apply(
        &mut self,
        request: &Organize,
        confirmed: &str,
        policy: &Policy,
        journal: &Journal,
    ) -> Result<Report> {
        let pending = self.pending.take().filter(|(held, _)| held == request);
        let Some((_, plan)) = pending else {
            return Err(Error::Unconfirmed);
        };
        apply(&plan, confirmed, policy, &mount_points(), journal)
    }
}

/// A plan that removes the empty folders under `root`.
pub fn empty_folders(root: &Path, settings: &Settings, policy: &Policy) -> Result<Plan> {
    let root = resolved(root);
    let mounts = mount_points();
    let mut empty = Vec::new();
    let mut pending = vec![root.clone()];
    while let Some(dir) = pending.pop() {
        let entries = std::fs::read_dir(&dir).map_err(|e| Error::Io(dir.clone(), e))?;
        let mut any = false;
        for entry in entries {
            any = true;
            let entry = entry.map_err(|e| Error::Io(dir.clone(), e))?;
            let kind = entry.file_type().map_err(|e| Error::Io(entry.path(), e))?;
            if kind.is_dir() && !mounts.contains(&entry.path()) {
                pending.push(entry.path());
            }
        }
        let excluded = settings.exclusions.matches(&root, &dir.join("_"));
        if !any && dir != root && !excluded && policy.protection(&dir).is_none() {
            empty.push(dir);
        }
    }
    let requests = empty.into_iter().map(Request::delete).collect();
    Plan::build(requests, policy, &mounts)
}

/// Reverses everything a plan did, newest first. Occupied names get a new one.
pub fn undo(journal: &Journal, plan: &str) -> Result<Vec<(i64, Result<PathBuf>)>> {
    let mut results = Vec::new();
    for entry in journal.entries()? {
        if entry.plan != plan || entry.state != State::Done || entry.stored.is_none() {
            continue;
        }
        let mut restored = restore(journal, entry.id, None);
        let mut n = 1;
        while matches!(restored, Err(Error::Occupied(_))) && n < 100 {
            restored = restore(journal, entry.id, Some(&numbered(&entry.source, n)));
            n += 1;
        }
        results.push((entry.id, restored));
    }
    Ok(results)
}
