//! Package managers and system actions. A fixed table: nothing outside it can be run.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use crate::{
    Error, Journal, Level, Os, Outcome, Plan, PlannedCommand, Report, Result, State, Status,
};

pub struct SystemAction {
    pub id: &'static str,
    pub os: Os,
    /// Absolute paths where the program may live; empty for built-in file removal.
    pub program: &'static [&'static str],
    pub args: &'static [&'static str],
    pub privileged: bool,
    pub level: Level,
    /// Arguments that list what would be removed.
    preview: &'static [&'static str],
}

const fn action(
    id: &'static str,
    os: Os,
    program: &'static [&'static str],
    args: &'static [&'static str],
    privileged: bool,
    level: Level,
    preview: &'static [&'static str],
) -> SystemAction {
    SystemAction {
        id,
        os,
        program,
        args,
        privileged,
        level,
        preview,
    }
}

const PACMAN: &[&str] = &["/usr/bin/pacman"];
const APT: &[&str] = &["/usr/bin/apt-get"];
const DNF: &[&str] = &["/usr/bin/dnf"];
const BREW: &[&str] = &["/opt/homebrew/bin/brew", "/usr/local/bin/brew"];
const POWERSHELL: &[&str] = &["C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe"];
const DOCKER: &[&str] = &["/usr/bin/docker", "/usr/local/bin/docker"];

use Level::{Review, Safe};
use Os::{Linux, Mac, Windows};

pub static ACTIONS: &[SystemAction] = &[
    action(
        "pacman-cache",
        Linux,
        PACMAN,
        &["-Sc", "--noconfirm"],
        true,
        Safe,
        &[],
    ),
    action(
        "pacman-orphans",
        Linux,
        PACMAN,
        &["-Rns", "--noconfirm", "--"],
        true,
        Review,
        &["-Qtdq"],
    ),
    action("apt-cache", Linux, APT, &["clean"], true, Safe, &[]),
    action(
        "apt-orphans",
        Linux,
        APT,
        &["autoremove", "-y"],
        true,
        Review,
        &["-s", "autoremove"],
    ),
    action(
        "dnf-cache",
        Linux,
        DNF,
        &["clean", "packages"],
        true,
        Safe,
        &[],
    ),
    action(
        "dnf-orphans",
        Linux,
        DNF,
        &["autoremove", "-y"],
        true,
        Review,
        &["repoquery", "--unneeded", "--qf", "%{name}\n"],
    ),
    action(
        "flatpak-unused",
        Linux,
        &["/usr/bin/flatpak"],
        &["uninstall", "--unused", "--noninteractive"],
        false,
        Review,
        &[],
    ),
    action(
        "snap-revisions",
        Linux,
        &["/usr/bin/snap"],
        &["remove"],
        true,
        Review,
        &["list", "--all"],
    ),
    action(
        "journal",
        Linux,
        &["/usr/bin/journalctl"],
        &["--vacuum-time=14d"],
        true,
        Review,
        &[],
    ),
    action("coredumps", Linux, &[], &[], true, Review, &[]),
    action(
        "docker-prune",
        Linux,
        DOCKER,
        &["system", "prune", "--force"],
        false,
        Review,
        &[],
    ),
    action("windows-update-cache", Windows, &[], &[], true, Safe, &[]),
    action(
        "component-store",
        Windows,
        &["C:/Windows/System32/Dism.exe"],
        &["/Online", "/Cleanup-Image", "/StartComponentCleanup"],
        true,
        Review,
        &[],
    ),
    action(
        "recycle-bin",
        Windows,
        POWERSHELL,
        &[
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Clear-RecycleBin -Force",
        ],
        false,
        Review,
        &[],
    ),
    action("brew-cleanup", Mac, BREW, &["cleanup"], false, Review, &[]),
    action(
        "brew-autoremove",
        Mac,
        BREW,
        &["autoremove"],
        false,
        Review,
        &[],
    ),
    action(
        "docker-prune",
        Windows,
        &["C:/Program Files/Docker/Docker/resources/bin/docker.exe"],
        &["system", "prune", "--force"],
        false,
        Review,
        &[],
    ),
    action(
        "docker-prune",
        Mac,
        DOCKER,
        &["system", "prune", "--force"],
        false,
        Review,
        &[],
    ),
];

pub fn find(os: Os, id: &str) -> Option<&'static SystemAction> {
    ACTIONS.iter().find(|a| a.os == os && a.id == id)
}

/// Folders that only administrators can write to, emptied by age.
fn owned_folder(id: &str) -> Option<(&'static str, u64)> {
    match id {
        "coredumps" => Some(("/var/lib/systemd/coredump", 14)),
        "windows-update-cache" => Some(("C:/Windows/SoftwareDistribution/Download", 7)),
        _ => None,
    }
}

/// The outside world; tests replace it, so no real command ever runs there.
pub trait Host {
    fn exists(&self, path: &str) -> bool;
    /// Runs a program with separate arguments, a clean environment and no shell.
    fn output(&self, program: &str, args: &[&str]) -> io::Result<String>;
    /// Asks the system for permission and runs the helper.
    fn elevate(&self, id: &str, digest: &str) -> io::Result<()>;
    fn remove_old(&self, folder: &str, days: u64) -> io::Result<()> {
        remove_older(Path::new(folder), Duration::from_secs(days * 86_400))
    }
}

/// Removes old files below a folder without ever following a link.
pub fn remove_older(folder: &Path, age: Duration) -> io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        let meta = std::fs::symlink_metadata(&path)?;
        if meta.is_dir() && !crate::scan::is_link(&meta) {
            remove_older(&path, age)?;
            let _ = std::fs::remove_dir(&path);
        } else if meta.is_file()
            && SystemTime::now()
                .duration_since(meta.modified()?)
                .is_ok_and(|a| a >= age)
        {
            std::fs::remove_file(&path)?;
        }
    }
    Ok(())
}

pub struct RealHost;

const ENVIRONMENT: &[&str] = &["HOME", "XDG_RUNTIME_DIR", "USERPROFILE", "LOCALAPPDATA"];

impl Host for RealHost {
    fn exists(&self, path: &str) -> bool {
        Path::new(path).is_file()
    }

    fn output(&self, program: &str, args: &[&str]) -> io::Result<String> {
        let mut command = Command::new(program);
        command.args(args).env_clear().env("LC_ALL", "C");
        if cfg!(windows) {
            command
                .env("SystemRoot", "C:\\Windows")
                .env("PATH", "C:\\Windows\\System32");
        } else {
            command.env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin");
        }
        for name in ENVIRONMENT {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        let out = command.output()?;
        if !out.status.success() {
            let message = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(io::Error::other(format!("{}: {message}", out.status)));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn elevate(&self, id: &str, digest: &str) -> io::Result<()> {
        let helper = helper_path()?;
        let helper = helper
            .to_str()
            .ok_or_else(|| io::Error::other("unusable helper path"))?;
        // `id` comes from the table and `digest` is hex, so neither can add syntax.
        let (program, args): (&str, Vec<String>) = match Os::current() {
            Os::Linux => (
                "/usr/bin/pkexec",
                vec![helper.into(), id.into(), "--expect".into(), digest.into()],
            ),
            Os::Mac => {
                let quoted = helper.replace('\\', "\\\\").replace('"', "\\\"");
                let script = format!(
                    "do shell script (quoted form of \"{quoted}\") & \" {id} --expect {digest}\" with administrator privileges"
                );
                ("/usr/bin/osascript", vec!["-e".into(), script])
            }
            Os::Windows => {
                let quoted = quoted_for_powershell(helper);
                let script = format!(
                    "$p = Start-Process -FilePath '{quoted}' -ArgumentList '{id}','--expect','{digest}' -Verb RunAs -Wait -PassThru; exit $p.ExitCode"
                );
                (
                    POWERSHELL[0],
                    vec![
                        "-NoProfile".into(),
                        "-NonInteractive".into(),
                        "-Command".into(),
                        script,
                    ],
                )
            }
        };
        let status = Command::new(program).args(args).status()?;
        status.success().then_some(()).ok_or_else(|| {
            io::Error::other(format!("the helper failed or was not allowed: {status}"))
        })
    }
}

/// PowerShell treats the typographic quotes as quotes too.
pub(crate) fn quoted_for_powershell(text: &str) -> String {
    text.chars()
        .flat_map(|c| match c {
            '\'' | '\u{2018}'..='\u{201B}' => vec![c, c],
            _ => vec![c],
        })
        .collect()
}

/// The helper installed next to this program. A writable one is never elevated.
fn helper_path() -> io::Result<PathBuf> {
    let name = if cfg!(windows) {
        "reforged-helper.exe"
    } else {
        "reforged-helper"
    };
    let path = std::env::current_exe()?.with_file_name(name);
    let meta = std::fs::metadata(&path)?;
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let open = |m: &std::fs::Metadata| m.uid() != 0 || m.mode() & 0o022 != 0;
        // A folder someone else can write to would let them swap the file.
        if open(&meta)
            || path
                .ancestors()
                .skip(1)
                .any(|a| std::fs::metadata(a).map_or(true, |m| open(&m)))
        {
            return Err(io::Error::other(
                "this installation cannot run administrator actions",
            ));
        }
    }
    let _ = meta;
    Ok(path)
}

fn program(action: &SystemAction, host: &dyn Host) -> io::Result<&'static str> {
    let found = action.program.iter().find(|p| host.exists(p));
    found
        .copied()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "not installed"))
}

/// Package names only: nothing that could read as an option or a path.
fn valid_target(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "@._+:-".contains(c))
}

/// Reads the list a preview printed.
pub fn parse_targets(id: &str, output: &str) -> Vec<String> {
    let lines = output.lines().map(str::trim).filter(|l| !l.is_empty());
    let mut targets: Vec<String> = match id {
        "apt-orphans" => lines
            .filter_map(|l| l.strip_prefix("Remv ")?.split(' ').next())
            .map(str::to_string)
            .collect(),
        "snap-revisions" => lines
            .filter_map(|l| {
                let columns: Vec<&str> = l.split_whitespace().collect();
                let disabled = columns.last()?.split(',').any(|n| n == "disabled");
                (disabled && columns.len() >= 6).then(|| format!("{}:{}", columns[0], columns[2]))
            })
            .collect(),
        _ => lines.map(str::to_string).collect(),
    };
    targets.retain(|t| valid_target(t));
    targets.sort();
    targets.dedup();
    targets
}

pub fn targets(action: &SystemAction, host: &dyn Host) -> io::Result<Vec<String>> {
    if action.preview.is_empty() {
        return Ok(Vec::new());
    }
    let program = program(action, host)?;
    // pacman exits 1 when there is nothing to list.
    match host.output(program, action.preview) {
        Ok(out) => Ok(parse_targets(action.id, &out)),
        Err(e) if action.id == "pacman-orphans" && e.to_string().ends_with(": ") => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// The actions this system can offer now, with what each would remove.
pub fn available(os: Os, host: &dyn Host) -> Vec<PlannedCommand> {
    let usable = ACTIONS.iter().filter(|a| a.os == os);
    usable
        .filter(|a| match owned_folder(a.id) {
            Some((folder, _)) => Path::new(folder).is_dir(),
            None => program(a, host).is_ok(),
        })
        .filter_map(|a| {
            let targets = targets(a, host).ok()?;
            let nothing = !a.preview.is_empty() && targets.is_empty();
            (!nothing).then(|| PlannedCommand {
                id: a.id.into(),
                targets,
                privileged: a.privileged,
            })
        })
        .collect()
}

pub fn digest(targets: &[String]) -> String {
    blake3::hash(targets.join("\n").as_bytes())
        .to_hex()
        .to_string()
}

fn execute(action: &SystemAction, targets: &[String], host: &dyn Host) -> io::Result<()> {
    if let Some((folder, days)) = owned_folder(action.id) {
        return host.remove_old(folder, days);
    }
    let program = program(action, host)?;
    let mut args = action.args.to_vec();
    match action.id {
        "pacman-orphans" => args.extend(targets.iter().map(String::as_str)),
        "snap-revisions" => {
            for target in targets {
                let (name, revision) = target
                    .split_once(':')
                    .ok_or_else(|| io::Error::other("bad revision"))?;
                host.output(
                    program,
                    &["remove", name, &format!("--revision={revision}")],
                )?;
            }
            return Ok(());
        }
        _ => {}
    }
    host.output(program, &args).map(drop)
}

/// Runs the commands of a confirmed plan. Their effects cannot be undone.
pub fn run_commands(
    plan: &Plan,
    confirmed: &str,
    os: Os,
    host: &dyn Host,
    journal: &Journal,
) -> Result<Report> {
    if !plan.confirmed_by(confirmed) {
        return Err(Error::Unconfirmed);
    }
    let mut report = Report::default();
    for command in plan.commands() {
        let mut outcome = Outcome {
            path: (&command.id).into(),
            status: Status::Done,
            entry: None,
        };
        let current = find(os, &command.id)
            .filter(|a| a.privileged == command.privileged)
            .map(|a| (a, targets(a, host)));
        match current {
            Some((action, Ok(now))) if now == command.targets => {
                let id = journal.begin_command(plan.hash(), action.id)?;
                let result = match action.privileged {
                    true => host.elevate(action.id, &digest(&now)),
                    false => execute(action, &now, host),
                };
                match result {
                    Ok(()) => journal.set_state(id, State::Done, None)?,
                    Err(e) => {
                        journal.set_state(id, State::Failed, Some(&e.to_string()))?;
                        outcome.status = Status::Failed(e.to_string());
                    }
                }
                outcome.entry = Some(id);
            }
            Some((_, Ok(_))) => {
                outcome.status = Status::Skipped("the list changed since the plan".into())
            }
            Some((_, Err(e))) => outcome.status = Status::Failed(e.to_string()),
            None => outcome.status = Status::Skipped("unknown action".into()),
        }
        report.outcomes.push(outcome);
    }
    Ok(report)
}

/// The whole job of the privileged helper. It trusts nothing it is given.
pub fn helper(args: &[String], os: Os, host: &dyn Host) -> std::result::Result<(), String> {
    let [id, flag, expected] = args else {
        return Err("usage: reforged-helper <action> --expect <digest>".into());
    };
    let hex = expected.len() == 64 && expected.bytes().all(|b| b.is_ascii_hexdigit());
    if flag != "--expect" || !hex {
        return Err("invalid arguments".into());
    }
    let action = find(os, id)
        .filter(|a| a.privileged)
        .ok_or("unknown action")?;
    let now = targets(action, host).map_err(|e| e.to_string())?;
    if digest(&now) != *expected {
        return Err("what would be removed changed; review it again".into());
    }
    execute(action, &now, host).map_err(|e| e.to_string())
}
