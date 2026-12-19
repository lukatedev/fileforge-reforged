//! Installed programs. Removing one is always done by its own uninstaller.

use std::io;

use crate::system::Host;
use crate::{Env, Os};

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub name: String,
    pub version: String,
    pub size: Option<u64>,
    /// Windows: the uninstall command. Linux: what to type. macOS: the application.
    pub uninstall: String,
}

/// `name\tversion\tsize` lines, as printed by dpkg-query and rpm.
pub fn parse_table(output: &str, unit: u64, remove: &str) -> Vec<Program> {
    output
        .lines()
        .filter_map(|line| {
            let mut columns = line.split('\t');
            let name = columns.next()?.trim();
            (!name.is_empty()).then(|| Program {
                name: name.into(),
                version: columns.next().unwrap_or_default().into(),
                size: columns
                    .next()
                    .and_then(|s| s.trim().parse::<u64>().ok())
                    .map(|s| s * unit),
                uninstall: format!("{remove} {name}"),
            })
        })
        .collect()
}

/// `name version` lines, as printed by pacman.
pub fn parse_pacman(output: &str) -> Vec<Program> {
    output
        .lines()
        .filter_map(|line| line.trim().split_once(' '))
        .map(|(name, version)| Program {
            name: name.into(),
            version: version.into(),
            size: None,
            uninstall: format!("sudo pacman -Rs {name}"),
        })
        .collect()
}

/// What the person installed, from whichever package manager is there.
fn linux(host: &dyn Host) -> io::Result<Vec<Program>> {
    if host.exists("/usr/bin/pacman") {
        return Ok(parse_pacman(&host.output("/usr/bin/pacman", &["-Qe"])?));
    }
    if host.exists("/usr/bin/dpkg-query") {
        let format = "-f=${Package}\t${Version}\t${Installed-Size}\n";
        let out = host.output("/usr/bin/dpkg-query", &["-W", format])?;
        return Ok(parse_table(&out, 1024, "sudo apt remove"));
    }
    if host.exists("/usr/bin/rpm") {
        let format = "%{NAME}\t%{VERSION}\t%{SIZE}\n";
        let out = host.output("/usr/bin/rpm", &["-qa", "--qf", format])?;
        return Ok(parse_table(&out, 1, "sudo dnf remove"));
    }
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "no supported package manager",
    ))
}

fn mac(env: &Env) -> io::Result<Vec<Program>> {
    let mut found = Vec::new();
    for folder in [env.root.join("Applications"), env.home.join("Applications")] {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "app") {
                found.push(Program {
                    name: path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    version: String::new(),
                    size: None,
                    uninstall: path.to_string_lossy().into_owned(),
                });
            }
        }
    }
    Ok(found)
}

#[cfg(windows)]
fn windows() -> io::Result<Vec<Program>> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    const KEYS: [&str; 2] = [
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
        r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
    ];
    let mut found = Vec::new();
    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        for path in KEYS {
            let Ok(key) = RegKey::predef(hive).open_subkey(path) else {
                continue;
            };
            for name in key.enum_keys().flatten() {
                let Ok(entry) = key.open_subkey(name) else {
                    continue;
                };
                let text = |value: &str| entry.get_value::<String, _>(value).unwrap_or_default();
                let system = entry.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1;
                let (display, uninstall) = (text("DisplayName"), text("UninstallString"));
                if system || display.is_empty() || uninstall.is_empty() {
                    continue;
                }
                found.push(Program {
                    name: display,
                    version: text("DisplayVersion"),
                    size: entry
                        .get_value::<u32, _>("EstimatedSize")
                        .ok()
                        .map(|s| u64::from(s) * 1024),
                    uninstall,
                });
            }
        }
    }
    Ok(found)
}

#[cfg(not(windows))]
fn windows() -> io::Result<Vec<Program>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "only on Windows",
    ))
}

pub fn installed(os: Os, env: &Env, host: &dyn Host) -> io::Result<Vec<Program>> {
    let mut programs = match os {
        Os::Linux => linux(host)?,
        Os::Mac => mac(env)?,
        Os::Windows => windows()?,
    };
    programs.sort_by_key(|p| p.name.to_lowercase());
    programs.dedup_by(|a, b| a.name == b.name && a.version == b.version);
    Ok(programs)
}

/// Every name installed, dependencies included, to recognise leftover data. Empty if unsure.
pub fn installed_names(os: Os, env: &Env, host: &dyn Host) -> Vec<String> {
    let listed = match os {
        Os::Linux if host.exists("/usr/bin/pacman") => host
            .output("/usr/bin/pacman", &["-Qq"])
            .map(|out| out.lines().map(str::to_string).collect()),
        _ => installed(os, env, host).map(|p| p.into_iter().map(|p| p.name).collect()),
    };
    listed.unwrap_or_default()
}

/// Splits `"C:\x\uninstall.exe" /S` or `MsiExec.exe /X{..}` into program and the rest.
pub fn split_command(command: &str) -> Option<(&str, &str)> {
    let command = command.trim();
    if let Some(quoted) = command.strip_prefix('"') {
        let (program, rest) = quoted.split_once('"')?;
        return Some((program, rest.trim_start()));
    }
    let end = command.to_ascii_lowercase().find(".exe").map(|i| i + 4)?;
    Some((&command[..end], command[end..].trim_start()))
}

/// Opens the program's own uninstaller. On Linux the command is shown instead.
pub fn open_uninstaller(program: &Program) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let (exe, rest) = split_command(&program.uninstall)
            .ok_or_else(|| io::Error::other("unrecognised uninstall command"))?;
        std::process::Command::new(exe)
            .raw_arg(rest)
            .spawn()
            .map(drop)
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/bin/open")
            .args(["-R", &program.uninstall])
            .spawn()
            .map(drop)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = program;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "run the command shown",
        ))
    }
}
