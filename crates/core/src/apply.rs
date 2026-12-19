use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::plan::real_path;
use crate::scan::device;
use crate::{
    Action, Cancel, Entry, Error, Item, Journal, Level, Plan, Policy, Result, State, fingerprint,
};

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
    /// Stopped on request; the remaining items were not touched.
    pub cancelled: bool,
}

impl Report {
    pub fn is_complete(&self) -> bool {
        !self.cancelled && self.outcomes.iter().all(|o| o.status == Status::Done)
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
    apply_with(
        plan,
        confirmed,
        policy,
        mounts,
        journal,
        &Cancel::default(),
        &mut |_, _| Ok(()),
    )
}

pub fn apply_with(
    plan: &Plan,
    confirmed: &str,
    policy: &Policy,
    mounts: &[PathBuf],
    journal: &Journal,
    cancel: &Cancel,
    hook: &mut Hook,
) -> Result<Report> {
    if !plan.confirmed_by(confirmed) {
        return Err(Error::Unconfirmed);
    }
    let mut report = Report::default();
    for item in plan.items() {
        if cancel.is_cancelled() {
            report.cancelled = true;
            break;
        }
        let (status, entry) = match check(item, policy, mounts) {
            Err(reason) => (Status::Skipped(reason), None),
            // A journal error stops everything: nothing happens unrecorded.
            Ok(()) => {
                let id = journal.begin(plan.hash(), item)?;
                let status = match act(item, id, journal, hook)? {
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
                Action::Move | Action::Copy | Action::Command => {}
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
    if let Some(app) = policy.open_app(&item.apps) {
        return Err(format!("close {app} first"));
    }
    if let Some(reason) = policy.protection_of(&item.path, item.databases) {
        return Err(format!("protected: {reason}"));
    }
    if real_path(&item.path).map_err(|e| e.to_string())? != item.path {
        return Err("a parent folder was replaced by a link".into());
    }
    let now = fingerprint(&item.path, policy, mounts, item.databases).map_err(|e| e.to_string())?;
    if now != item.fingerprint {
        return Err("changed since the plan was made".into());
    }
    if item.action == Action::Delete
        && item.level != Level::Safe
        && !(now.is_dir && now.entries == 0)
    {
        return Err("only safe items can be deleted".into());
    }
    if let Some(to) = &item.destination {
        if let Some(reason) = policy.protection(to) {
            return Err(format!("protected destination: {reason}"));
        }
        if exists(to) {
            return Err("the destination is taken".into());
        }
    }
    if let Some(keeper) = &item.keeper
        && !same_content(keeper, &item.path).unwrap_or(false)
    {
        return Err("the copy to keep is gone or different".into());
    }
    Ok(())
}

fn act(item: &Item, id: i64, journal: &Journal, hook: &mut Hook) -> Result<io::Result<()>> {
    let path = &item.path;
    let stored = match item.action {
        Action::Delete | Action::Command => None,
        Action::Move | Action::Copy => item.destination.clone(),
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
        match (&stored, item.action) {
            (Some(to), Action::Copy) => copy_new(path, to)?,
            (Some(to), Action::Move) => move_new(path, to)?,
            // A rename stays on one disk, so content, dates and permissions are untouched.
            (Some(slot), _) => fs::rename(path, slot)?,
            (None, _) if item.fingerprint.is_dir && item.fingerprint.entries == 0 => {
                fs::remove_dir(path)?
            }
            (None, _) if item.fingerprint.is_dir => fs::remove_dir_all(path)?,
            (None, _) => fs::remove_file(path)?,
        }
        hook(Step::Acted, path)
    })())
}

/// A free slot in a quarantine on the same disk as the item.
fn vault_slot(journal: &Journal, item: &Item, id: i64) -> io::Result<PathBuf> {
    let own = fs::metadata(journal.dir())?;
    // Windows reports no device numbers, so there the drive letter tells disks apart.
    let same_disk = match cfg!(windows) {
        true => journal.dir().components().next() == item.path.components().next(),
        false => device(&own) == item.fingerprint.device,
    };
    let vault = if same_disk {
        journal.dir().join("quarantine")
    } else {
        // The highest folder of that disk that is ours; never a shared one like /tmp.
        item.path
            .ancestors()
            .skip(1)
            .take_while(|a| fs::metadata(a).is_ok_and(|m| device(&m) == item.fingerprint.device))
            .filter(|a| fs::metadata(a).is_ok_and(|m| private(&m, &own)))
            .last()
            .map(|top| top.join(".fileforge-quarantine"))
            .ok_or_else(|| io::Error::other("no quarantine possible on that disk"))?
    };
    // Two data folders sharing a disk must not collide.
    let owner = blake3::hash(journal.dir().as_os_str().as_encoded_bytes()).to_hex();
    let slot = vault.join(format!("{id}-{}", &owner[..8]));
    fs::create_dir_all(&slot)?;
    // Someone else must not be able to point the vault elsewhere.
    let made = fs::symlink_metadata(&vault)?;
    if !made.is_dir() || !private(&made, &own) {
        return Err(io::Error::other("the quarantine folder is not ours"));
    }
    #[cfg(unix)]
    fs::set_permissions(&vault, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    let name = item
        .path
        .file_name()
        .ok_or_else(|| io::Error::other("no file name"))?;
    Ok(slot.join(name))
}

/// Writable by us and not open to everyone.
#[cfg(unix)]
fn private(folder: &fs::Metadata, own: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    folder.uid() == own.uid() && folder.mode() & 0o002 == 0
}

#[cfg(not(unix))]
fn private(folder: &fs::Metadata, _: &fs::Metadata) -> bool {
    !folder.permissions().readonly()
}

pub(crate) fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Byte by byte; a hash is never trusted before removing something.
pub(crate) fn same_content(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut a, mut b) = (fs::File::open(a)?, fs::File::open(b)?);
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    let (mut left, mut right) = (vec![0; 64 * 1024], vec![0; 64 * 1024]);
    loop {
        let read = a.read(&mut left)?;
        if read == 0 {
            return Ok(true);
        }
        b.read_exact(&mut right[..read])?;
        if left[..read] != right[..read] {
            return Ok(false);
        }
    }
}

/// Where a copy is assembled before it takes its final name.
fn partial(to: &Path) -> PathBuf {
    let mut name = std::ffi::OsString::from(".");
    name.push(to.file_name().unwrap_or_default());
    name.push(".fileforge-partial");
    to.with_file_name(name)
}

/// Gives `from` the name `to` without ever replacing what is there.
fn publish(from: &Path, to: &Path) -> io::Result<()> {
    if exists(to) {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    if fs::symlink_metadata(from)?.is_file() {
        // Linking fails atomically if the name was taken meanwhile.
        match fs::hard_link(from, to) {
            Ok(()) => return fs::remove_file(from),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e),
            // Disks without hard links fall through to a rename.
            Err(_) => {}
        }
    }
    fs::rename(from, to)
}

fn copy_new(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    let part = partial(to);
    let result = (|| {
        fs::copy(from, &part)?;
        let modified = fs::metadata(from)?.modified()?;
        fs::File::options()
            .write(true)
            .open(&part)?
            .set_modified(modified)?;
        publish(&part, to)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

/// A move; across disks a file is copied, verified and only then removed.
fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    match publish(from, to) {
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices && from.is_file() => {
            copy_new(from, to)?;
            if !same_content(from, to)? {
                return Err(io::Error::other("the copy differs; original kept"));
            }
            fs::remove_file(from)
        }
        other => other,
    }
}

/// Puts an item back where it was, or at `to`.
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
        action,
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
    if action == Action::Copy {
        // Undoing a copy removes it, but only while the original still holds the same bytes.
        if !same_content(&source, &stored).unwrap_or(false) {
            return Err(Error::Unsupported(
                stored,
                "the copy or the original changed",
            ));
        }
        fs::remove_file(&stored).map_err(|e| Error::Io(stored.clone(), e))?;
        journal.set_state(id, State::Restored, None)?;
        return Ok(source);
    }
    let target = to.map(Path::to_path_buf).unwrap_or(source);
    if exists(&target) {
        return Err(Error::Occupied(target));
    }
    journal.set_target(id, &target)?;
    journal.set_state(id, State::Restoring, None)?;
    let moved = hook(Step::Act, &target).and_then(|()| move_new(&stored, &target));
    if let Err(e) = moved {
        journal.set_state(id, State::Done, Some(&e.to_string()))?;
        return Err(match e.kind() {
            io::ErrorKind::AlreadyExists => Error::Occupied(target),
            _ => Error::Io(target, e),
        });
    }
    let _ = hook(Step::Acted, &target);
    journal.set_state(id, State::Restored, None)?;
    if action == Action::Quarantine
        && let Some(slot) = stored.parent()
    {
        let _ = fs::remove_dir(slot);
    }
    Ok(target)
}

/// Quarantined items past their 30 days. Nothing is removed without `purge`.
pub fn expired(journal: &Journal, now: std::time::SystemTime) -> Result<Vec<Entry>> {
    let now = now
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut entries = journal.entries()?;
    entries.retain(|e| {
        e.action == Action::Quarantine
            && e.state == State::Done
            && now.saturating_sub(e.created) >= 30 * 86_400
    });
    Ok(entries)
}

/// Deletes quarantined items for good, only the ones the person confirmed by id.
pub fn purge(journal: &Journal, ids: &[i64]) -> Result<u64> {
    let mut freed = 0;
    for &id in ids {
        let entry = journal.get(id)?.filter(|e| e.state == State::Done);
        let Some(Entry {
            action: Action::Quarantine,
            stored: Some(stored),
            size,
            ..
        }) = entry
        else {
            return Err(Error::Unsupported(
                PathBuf::from(id.to_string()),
                "not in quarantine",
            ));
        };
        let io = |e| Error::Io(stored.clone(), e);
        match fs::symlink_metadata(&stored).map_err(io)?.is_dir() {
            true => fs::remove_dir_all(&stored).map_err(io)?,
            false => fs::remove_file(&stored).map_err(io)?,
        }
        journal.set_state(id, State::Purged, None)?;
        if let Some(slot) = stored.parent() {
            let _ = fs::remove_dir(slot);
        }
        freed += size;
    }
    Ok(freed)
}

/// Settles what an interruption left half done, by looking at the disk. Never loses data.
pub fn recover(journal: &Journal) -> Result<Vec<Entry>> {
    let mut settled = Vec::new();
    for entry in journal.entries()? {
        let stored = entry.stored.as_deref();
        let source = entry.source.as_path();
        // A file under both names: the second link was made and the first not yet removed.
        let unlink = |extra: &Path| fs::remove_file(extra).map_err(|e| Error::Io(extra.into(), e));
        let (state, detail) = match entry.state {
            State::Pending => {
                let done = match (entry.action, stored) {
                    (Action::Delete, _) => !exists(source),
                    // Whether a command finished cannot be seen from the disk.
                    (Action::Command, _) => false,
                    (Action::Copy, Some(to)) => {
                        let _ = fs::remove_file(partial(to));
                        same_content(source, to).unwrap_or(false)
                    }
                    (_, Some(to)) => {
                        if exists(to) && exists(source) && same_file(source, to) {
                            unlink(source)?;
                        }
                        exists(to) && !exists(source)
                    }
                    (_, None) => false,
                };
                match done {
                    true => (State::Done, None),
                    false => (State::Failed, Some("interrupted before finishing")),
                }
            }
            State::Restoring => {
                let Some(stored) = stored else { continue };
                let target = entry.target.as_deref().unwrap_or(source);
                if exists(stored) && exists(target) && same_file(stored, target) {
                    unlink(stored)?;
                }
                match (exists(stored), exists(target)) {
                    (false, true) => (State::Restored, None),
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

pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    matches!(
        (same_file::Handle::from_path(a), same_file::Handle::from_path(b)),
        (Ok(a), Ok(b)) if a == b
    )
}
