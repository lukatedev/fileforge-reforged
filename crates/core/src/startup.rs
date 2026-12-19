//! What starts with the session. Entries are switched off and on again, never deleted.

use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::system::Host;
use crate::{Env, Error, Os, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupEntry {
    /// Unique within a listing; the only thing needed to switch it.
    pub id: String,
    pub name: String,
    pub enabled: bool,
}

/// Where entries of one kind live, and where they wait while off.
struct Folder {
    kind: String,
    active: PathBuf,
    parked: PathBuf,
    suffix: &'static str,
}

fn folders(env: &Env, os: Os) -> Vec<Folder> {
    let folder = |kind: &str, active: PathBuf, parked: PathBuf, suffix| Folder {
        kind: kind.into(),
        active,
        parked,
        suffix,
    };
    match os {
        Os::Linux => {
            let systemd = env.home.join(".config/systemd/user");
            let parked = env.home.join(".config/systemd/user-fileforge-off");
            let mut found = vec![folder(
                "autostart",
                env.home.join(".config/autostart"),
                env.home.join(".config/autostart-fileforge-off"),
                ".desktop",
            )];
            let mut wants: Vec<String> = [&systemd, &parked]
                .iter()
                .flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".wants"))
                .collect();
            wants.sort();
            wants.dedup();
            found.extend(
                wants
                    .iter()
                    .map(|w| folder(w, systemd.join(w), parked.join(w), "")),
            );
            found
        }
        Os::Mac => vec![folder(
            "launch-agent",
            env.home.join("Library/LaunchAgents"),
            env.home.join("Library/LaunchAgents (off)"),
            ".plist",
        )],
        Os::Windows => {
            let programs = env.roaming.join("Microsoft/Windows/Start Menu/Programs");
            vec![folder(
                "startup-folder",
                programs.join("Startup"),
                programs.join("Startup (off)"),
                "",
            )]
        }
    }
}

fn names(dir: &Path, suffix: &str) -> Vec<String> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries
        .filter(|e| !e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(suffix) && n != "desktop.ini")
        .collect()
}

pub fn file_entries(env: &Env, os: Os) -> Vec<StartupEntry> {
    let mut entries = Vec::new();
    for folder in folders(env, os) {
        for (dir, enabled) in [(&folder.active, true), (&folder.parked, false)] {
            entries.extend(
                names(dir, folder.suffix)
                    .into_iter()
                    .map(|name| StartupEntry {
                        id: format!("{}/{name}", folder.kind),
                        name,
                        enabled,
                    }),
            );
        }
    }
    entries.sort_by(|a, b| a.id.cmp(&b.id));
    entries
}

/// Moves the entry between the two folders; the file itself is never opened or changed.
pub fn set_file_enabled(env: &Env, os: Os, id: &str, enabled: bool) -> Result<()> {
    // Paths come from the listing, never from the id as written.
    let found = file_entries(env, os)
        .into_iter()
        .find(|e| e.id == id && e.enabled != enabled);
    let folder = folders(env, os).into_iter().find(|f| {
        found
            .as_ref()
            .is_some_and(|e| e.id == format!("{}/{}", f.kind, e.name))
    });
    let (Some(entry), Some(folder)) = (found, folder) else {
        return Err(Error::Unsupported(id.into(), "no such startup entry"));
    };
    let (from, to) = match enabled {
        true => (folder.parked, folder.active),
        false => (folder.active, folder.parked),
    };
    let (from, to) = (from.join(&entry.name), to.join(&entry.name));
    if std::fs::symlink_metadata(&to).is_ok() {
        return Err(Error::Occupied(to));
    }
    let io = |e| Error::Io(from.clone(), e);
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(io)?;
    }
    std::fs::rename(&from, &to).map_err(io)
}

const POWERSHELL: &str = "C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe";

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Task {
    task_name: String,
    task_path: String,
    /// 1 is disabled in the scheduler's state enumeration.
    state: u8,
}

/// Tasks that run at logon, outside the ones that belong to Windows.
pub fn tasks(host: &dyn Host) -> io::Result<Vec<StartupEntry>> {
    let script = "$t = @(Get-ScheduledTask | Where-Object { $_.TaskPath -notlike '\\Microsoft\\*' -and \
        ($_.Triggers | Where-Object { $_.CimClass.CimClassName -eq 'MSFT_TaskLogonTrigger' }) } | \
        Select-Object TaskName, TaskPath, @{n='State';e={[int]$_.State}}); ConvertTo-Json -InputObject $t";
    let out = host.output(
        POWERSHELL,
        &["-NoProfile", "-NonInteractive", "-Command", script],
    )?;
    parse_tasks(&out)
}

pub fn parse_tasks(json: &str) -> io::Result<Vec<StartupEntry>> {
    if json.trim().is_empty() {
        return Ok(Vec::new());
    }
    let tasks: Vec<Task> = serde_json::from_str(json.trim())?;
    Ok(tasks
        .into_iter()
        .map(|t| StartupEntry {
            id: format!("{}{}", t.task_path, t.task_name),
            name: t.task_name,
            enabled: t.state != 1,
        })
        .collect())
}

pub fn set_task_enabled(host: &dyn Host, id: &str, enabled: bool) -> io::Result<()> {
    let task = tasks(host)?.into_iter().find(|t| t.id == id);
    let task = task.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such task"))?;
    let path = task.id.strip_suffix(&task.name).unwrap_or("\\");
    let verb = if enabled { "Enable" } else { "Disable" };
    let script = format!(
        "{verb}-ScheduledTask -TaskPath '{}' -TaskName '{}'",
        crate::system::quoted_for_powershell(path),
        crate::system::quoted_for_powershell(&task.name)
    );
    host.output(
        POWERSHELL,
        &["-NoProfile", "-NonInteractive", "-Command", &script],
    )
    .map(drop)
}

/// The Run key of the registry, switched the way Task Manager does it.
#[cfg(windows)]
pub mod registry {
    use std::io;

    use winreg::RegKey;
    use winreg::RegValue;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_BINARY};

    use super::StartupEntry;

    pub const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    pub const APPROVED: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    /// What `APPROVED` held before we changed it, to put it back as it was.
    pub const BACKUP: &str = r"Software\FileForgeReforged\Startup";

    pub struct Keys<'a> {
        pub run: &'a str,
        pub approved: &'a str,
        pub backup: &'a str,
    }

    pub const USER: Keys = Keys {
        run: RUN,
        approved: APPROVED,
        backup: BACKUP,
    };

    fn open(path: &str) -> io::Result<RegKey> {
        let user = RegKey::predef(HKEY_CURRENT_USER);
        Ok(user
            .create_subkey_with_flags(path, KEY_READ | KEY_SET_VALUE)?
            .0)
    }

    /// Odd first byte means switched off.
    fn is_off(value: Option<&RegValue>) -> bool {
        value
            .and_then(|v| v.bytes.first())
            .is_some_and(|b| b % 2 == 1)
    }

    pub fn entries(keys: &Keys) -> io::Result<Vec<StartupEntry>> {
        let approved = open(keys.approved)?;
        let run = open(keys.run)?;
        run.enum_values()
            .map(|value| {
                let (name, _) = value?;
                let enabled = !is_off(approved.get_raw_value(&name).ok().as_ref());
                Ok(StartupEntry {
                    id: format!("run/{name}"),
                    name,
                    enabled,
                })
            })
            .collect()
    }

    pub fn set_enabled(keys: &Keys, name: &str, enabled: bool) -> io::Result<()> {
        if !entries(keys)?
            .iter()
            .any(|e| e.name == name && e.enabled != enabled)
        {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "no such startup entry",
            ));
        }
        let (approved, backup) = (open(keys.approved)?, open(keys.backup)?);
        let binary = |bytes: Vec<u8>| RegValue {
            bytes: bytes.into(),
            vtype: REG_BINARY,
        };
        if !enabled {
            // An empty backup records that there was no value.
            let before = approved
                .get_raw_value(name)
                .map(|v| v.bytes.to_vec())
                .unwrap_or_default();
            backup.set_raw_value(name, &binary(before))?;
            let mut off = vec![0; 12];
            off[0] = 3;
            return approved.set_raw_value(name, &binary(off));
        }
        match backup.get_raw_value(name) {
            Ok(before) if before.bytes.is_empty() => approved.delete_value(name)?,
            Ok(before) if !is_off(Some(&before)) => approved.set_raw_value(name, &before)?,
            _ => {
                let mut on = vec![0; 12];
                on[0] = 2;
                approved.set_raw_value(name, &binary(on))?;
            }
        }
        let _ = backup.delete_value(name);
        Ok(())
    }
}
