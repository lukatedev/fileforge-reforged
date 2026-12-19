use std::io;
use std::path::{Path, PathBuf};

use crate::plan::real_path;
use crate::scan::device;
use crate::{Action, Entry, Error, Item, Journal, Plan, Policy, Result, State, fingerprint};

/// Points where an interruption or an I/O error can strike; tests inject them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Intent is in the journal, nothing has changed yet.
    Recorded,
    /// About to change the disk.
    Act,
    /// The disk changed, the journal does not know yet.
    Acted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Done,
    Skipped(String),
    Failed(String),
}

#[derive(Debug)]
pub struct Outcome {
    pub path: PathBuf,
    pub status: Status,
    pub entry: Option<i64>,
}

#[derive(Debug, Default)]
pub struct Report {
    pub outcomes: Vec<Outcome>,
    pub freed: u64,
    pub quarantined: u64,
}

impl Report {
    pub fn is_complete(&self) -> bool {
        self.outcomes.iter().all(|o| o.status == Status::Done)
    }
}

type Hook<'a> = dyn FnMut(Step, &Path) -> io::Result<()> + 'a;

pub fn apply(
    plan: &Plan,
    confirmed: &str,
    policy: &Policy,
    mounts: &[PathBuf],
    journal: &Journal,
) -> Result<Report> {
    apply_with(plan, confirmed, policy, mounts, journal, &mut |_, _| Ok(()))
}

pub fn apply_with(
    plan: &Plan,
    confirmed: &str,
    policy: &Policy,
    mounts: &[PathBuf],
    journal: &Journal,
    hook: &mut Hook,
) -> Result<Report> {
    if !plan.confirmed_by(confirmed) {
        return Err(Error::Unconfirmed);
    }
    let mut report = Report::default();
    for item in plan.items() {
        let (status, entry) = match check(item, policy, mounts) {
            Err(reason) => (Status::Skipped(reason), None),
            // A journal error stops everything: nothing happens unrecorded.
            Ok(()) => {
                let id =
                    journal.begin(plan.hash(), item.action, &item.path, item.fingerprint.size)?;
                let result = act(item, id, journal, hook)?;
                let status = match result {
                    Ok(()) => {
                        journal.set_state(id, State::Done, None)?;
                        Status::Done
                    }
                    Err(e) => {
                        let reason = e.to_string();
                        journal.set_state(id, State::Failed, Some(&reason))?;
                        Status::Failed(reason)
                    }
                };
                (status, Some(id))
            }
        };
        if status == Status::Done {
            match item.action {
                Action::Delete => report.freed += item.fingerprint.size,
                Action::Quarantine => report.quarantined += item.fingerprint.size,
            }
        }
        report.outcomes.push(Outcome {
            path: item.path.clone(),
            status,
            entry,
        });
    }
    Ok(report)
}

/// Everything verified at planning time is verified again.
fn check(item: &Item, policy: &Policy, mounts: &[PathBuf]) -> std::result::Result<(), String> {
    if let Some(reason) = policy.protection(&item.path) {
        return Err(format!("protected: {reason}"));
    }
    if real_path(&item.path).map_err(|e| e.to_string())? != item.path {
        return Err("a parent folder was replaced by a link".into());
    }
    let now = fingerprint(&item.path, policy, mounts).map_err(|e| e.to_string())?;
    if now != item.fingerprint {
        return Err("changed since the plan was made".into());
    }
    Ok(())
}

fn act(item: &Item, id: i64, journal: &Journal, hook: &mut Hook) -> Result<io::Result<()>> {
    let path = &item.path;
    let stored = match item.action {
        Action::Delete => None,
        Action::Quarantine => match vault_slot(journal, item, id) {
            Ok(slot) => {
                journal.set_stored(id, &slot)?;
                Some(slot)
            }
            Err(e) => return Ok(Err(e)),
        },
    };
    Ok((|| {
        hook(Step::Recorded, path)?;
        hook(Step::Act, path)?;
        match &stored {
            // A rename stays on one disk, so content, dates and permissions are untouched.
            Some(slot) => std::fs::rename(path, slot)?,
            None if item.fingerprint.is_dir => std::fs::remove_dir_all(path)?,
            None => std::fs::remove_file(path)?,
        }
        hook(Step::Acted, path)
    })())
}

/// A free slot in a quarantine on the same disk as the item.
fn vault_slot(journal: &Journal, item: &Item, id: i64) -> io::Result<PathBuf> {
    let own = std::fs::metadata(journal.dir())?;
    let vault = if device(&own) == item.fingerprint.device {
        journal.dir().join("quarantine")
    } else {
        // The highest folder of that disk that we can write to.
        item.path
            .ancestors()
            .skip(1)
            .take_while(|a| {
                std::fs::metadata(a).is_ok_and(|m| device(&m) == item.fingerprint.device)
            })
            .filter(|a| !std::fs::metadata(a).is_ok_and(|m| m.permissions().readonly()))
            .last()
            .map(|top| top.join(".fileforge-quarantine"))
            .ok_or_else(|| io::Error::other("no quarantine possible on that disk"))?
    };
    let slot = vault.join(format!(
        "{id}-{}",
        &blake3::hash(journal.dir().as_os_str().as_encoded_bytes()).to_hex()[..8]
    ));
    std::fs::create_dir_all(&slot)?;
    let name = item
        .path
        .file_name()
        .ok_or_else(|| io::Error::other("no file name"))?;
    Ok(slot.join(name))
}

fn exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Moves without ever replacing what is at the destination.
fn move_no_clobber(from: &Path, to: &Path) -> Result<()> {
    let io = |e| Error::Io(to.into(), e);
    if exists(to) {
        return Err(Error::Occupied(to.into()));
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(io)?;
    }
    if std::fs::symlink_metadata(from).map_err(io)?.is_file() {
        // Linking fails atomically if the name was taken meanwhile.
        match std::fs::hard_link(from, to) {
            Ok(()) => return std::fs::remove_file(from).map_err(io),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                return Err(Error::Occupied(to.into()));
            }
            // Disks without hard links fall through to a rename.
            Err(_) => {}
        }
    }
    std::fs::rename(from, to).map_err(io)
}

/// Puts a quarantined item back, at its origin or at `to`.
pub fn restore(journal: &Journal, id: i64, to: Option<&Path>) -> Result<PathBuf> {
    restore_with(journal, id, to, &mut |_, _| Ok(()))
}

pub fn restore_with(
    journal: &Journal,
    id: i64,
    to: Option<&Path>,
    hook: &mut Hook,
) -> Result<PathBuf> {
    let entry = journal.get(id)?.filter(|e| e.state == State::Done);
    let Some(Entry {
        source,
        stored: Some(stored),
        ..
    }) = entry
    else {
        return Err(Error::Unsupported(
            PathBuf::from(id.to_string()),
            "nothing to restore",
        ));
    };
    let target = to.map(Path::to_path_buf).unwrap_or(source);
    if exists(&target) {
        return Err(Error::Occupied(target));
    }
    journal.set_target(id, &target)?;
    journal.set_state(id, State::Restoring, None)?;
    let moved = hook(Step::Act, &target)
        .map_err(|e| Error::Io(target.clone(), e))
        .and_then(|()| move_no_clobber(&stored, &target));
    if let Err(e) = moved {
        journal.set_state(id, State::Done, Some(&e.to_string()))?;
        return Err(e);
    }
    let _ = hook(Step::Acted, &target);
    journal.set_state(id, State::Restored, None)?;
    if let Some(slot) = stored.parent() {
        let _ = std::fs::remove_dir(slot);
    }
    Ok(target)
}

/// Settles what an interruption left half done, by looking at the disk. Never deletes data.
pub fn recover(journal: &Journal) -> Result<Vec<Entry>> {
    let mut settled = Vec::new();
    for entry in journal.entries()? {
        let stored = entry.stored.as_deref();
        let (state, detail) = match entry.state {
            State::Pending => match stored {
                Some(slot) if exists(slot) && !exists(&entry.source) => (State::Done, None),
                None if !exists(&entry.source) => (State::Done, None),
                _ => (State::Failed, Some("interrupted before finishing")),
            },
            State::Restoring => {
                let Some(slot) = stored else { continue };
                let target = entry.target.as_deref().unwrap_or(&entry.source);
                match (exists(slot), exists(target)) {
                    (false, true) => (State::Restored, None),
                    // Linked to the target but not yet unlinked from quarantine.
                    (true, true) if same_file(slot, target) => {
                        std::fs::remove_file(slot).map_err(|e| Error::Io(slot.into(), e))?;
                        (State::Restored, None)
                    }
                    _ => (State::Done, Some("restore interrupted")),
                }
            }
            _ => continue,
        };
        journal.set_state(entry.id, state, detail)?;
        settled.extend(journal.get(entry.id)?);
    }
    Ok(settled)
}

fn same_file(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        matches!((std::fs::metadata(a), std::fs::metadata(b)), (Ok(a), Ok(b)) if a.dev() == b.dev() && a.ino() == b.ino())
    }
    #[cfg(not(unix))]
    {
        matches!((std::fs::read(a), std::fs::read(b)), (Ok(a), Ok(b)) if a == b)
    }
}
