use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use reforged_core::{
    Action, Detection, Env, Finding, Journal, Level, Os, Plan, Policy, Request, ScanOptions,
    Status, apply, cleanup_rules, fingerprint, mount_points, programs, recover, restore, scan,
    startup, system,
};

#[derive(Parser)]
#[command(
    name = "fileforge",
    version,
    about = "Find what is left over and clean what you confirm"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Read-only analysis of a folder
    Scan { root: PathBuf },
    /// Say what a path is and whether it may be touched
    Explain { path: PathBuf },
    /// Read-only: what the cleanup catalog finds on this computer
    Cleanup,
    /// List what starts with the session
    Startup,
    /// List installed programs
    Programs,
    /// Write a plan; nothing changes yet. Catalog findings keep their own action
    Plan {
        paths: Vec<PathBuf>,
        /// A system action listed by `cleanup`
        #[arg(long = "action")]
        actions: Vec<String>,
        #[arg(long)]
        out: PathBuf,
    },
    /// Run a plan you have reviewed, giving back its hash
    Apply {
        plan: PathBuf,
        #[arg(long)]
        confirm: String,
    },
    /// List quarantined items, or put one back
    Restore {
        id: Option<i64>,
        #[arg(long)]
        to: Option<PathBuf>,
    },
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// File names are untrusted: control characters must not reach the terminal.
fn shown(path: &Path) -> String {
    path.to_string_lossy()
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

fn data_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("FILEFORGE_DATA") {
        return Ok(dir.into());
    }
    let base = dirs::data_local_dir().ok_or("no data folder on this system")?;
    Ok(base.join("fileforge-reforged"))
}

fn findings(env: &Env, policy: &Policy, mounts: &[PathBuf]) -> Vec<Finding> {
    let os = Os::current();
    let installed = programs::installed_names(os, env, &system::RealHost);
    let detection = Detection {
        env,
        policy,
        mounts,
        installed: &installed,
    };
    detection.run(&cleanup_rules(os))
}

fn run(command: Command) -> Result<bool> {
    let home = dirs::home_dir().ok_or("no home folder")?;
    let journal = Journal::open(&data_dir()?)?;
    let policy = Policy::new(&home, std::slice::from_ref(&journal.dir().to_path_buf()));
    let mounts = mount_points();
    let env = Env::system(&home);
    let os = Os::current();
    match command {
        Command::Cleanup => {
            for f in findings(&env, &policy, &mounts) {
                let note = f
                    .blocked_by
                    .map(|a| format!("  (close {a})"))
                    .unwrap_or_default();
                println!(
                    "{:>14}  {:<9?}  {}  {}{note}",
                    f.size,
                    f.level,
                    f.rule,
                    shown(&f.path)
                );
            }
            for command in system::available(os, &system::RealHost) {
                println!("action  {}  {}", command.id, command.targets.join(" "));
            }
        }
        Command::Startup => {
            for entry in startup::file_entries(&env, os) {
                let state = if entry.enabled { "on " } else { "off" };
                println!("{state}  {}", shown(Path::new(&entry.id)));
            }
        }
        Command::Programs => {
            for program in programs::installed(os, &env, &system::RealHost)? {
                println!("{}  {}", program.name, program.version);
            }
        }
        Command::Scan { root } => {
            let root = std::path::absolute(root)?;
            let options = ScanOptions {
                skip: mounts,
                largest: 10,
                ..Default::default()
            };
            let found = scan(&root, &options)?;
            println!("{} files, {} bytes", found.files, found.size);
            let mut children: Vec<_> = found.children.iter().collect();
            children.sort_by_key(|(_, c)| std::cmp::Reverse(c.size));
            for (path, child) in children {
                let level = policy.level(path);
                println!("{:>14}  {level:<9?}  {}", child.size, shown(path));
            }
            if !found.errors.is_empty() {
                println!("Could not read {} items:", found.errors.len());
                for error in &found.errors {
                    println!("  {}", shown(&error.path));
                }
            }
        }
        Command::Explain { path } => {
            let path = std::path::absolute(path)?;
            match policy.protection(&path) {
                Some(reason) => println!("{:?}: {reason}", Level::Protected),
                None => {
                    let print = fingerprint(&path, &policy, &mounts, false)?;
                    println!(
                        "{:?}: not in the catalog, your call. {} bytes, {} entries. Can be restored from quarantine.",
                        Level::Review,
                        print.size,
                        print.entries
                    );
                }
            }
        }
        Command::Plan {
            paths,
            actions,
            out,
        } => {
            let known = match paths.is_empty() {
                true => Vec::new(),
                false => findings(&env, &policy, &mounts),
            };
            let requests = paths
                .into_iter()
                .map(|path| {
                    let path = std::path::absolute(path)?;
                    let finding = known.iter().find(|f| f.path == path);
                    Ok(finding
                        .and_then(Finding::request)
                        .unwrap_or_else(|| Request::quarantine(path)))
                })
                .collect::<std::io::Result<_>>()?;
            let mut commands = system::available(os, &system::RealHost);
            commands.retain(|c| actions.contains(&c.id));
            if commands.len() != actions.len() {
                return Err("an action is not available on this system".into());
            }
            let plan = Plan::build(requests, &policy, &mounts)?.with_commands(commands);
            std::fs::write(&out, serde_json::to_vec_pretty(&plan)?)?;
            for item in plan.items() {
                let verb = match item.action {
                    Action::Delete => "delete (not recoverable, rebuilt on demand)",
                    _ => "quarantine",
                };
                println!("{verb}  {}", shown(&item.path));
            }
            for command in plan.commands() {
                let admin = if command.privileged {
                    ", asks for administrator"
                } else {
                    ""
                };
                println!(
                    "run {} (cannot be undone{admin})  {}",
                    command.id,
                    command.targets.join(" ")
                );
            }
            println!("Freed: {} bytes", plan.freed_bytes());
            println!("Held in quarantine: {} bytes", plan.quarantined_bytes());
            println!("Hash: {}", plan.hash());
        }
        Command::Apply { plan, confirm } => {
            let plan: Plan = serde_json::from_slice(&std::fs::read(plan)?)?;
            recover(&journal)?;
            let mut report = apply(&plan, &confirm, &policy, &mounts, &journal)?;
            let commands = system::run_commands(&plan, &confirm, os, &system::RealHost, &journal)?;
            report.outcomes.extend(commands.outcomes);
            for outcome in &report.outcomes {
                let status = match &outcome.status {
                    Status::Done => "done".into(),
                    Status::Skipped(why) => format!("skipped ({why})"),
                    Status::Failed(why) => format!("failed ({why})"),
                };
                println!("{status}  {}", shown(&outcome.path));
            }
            println!("Freed: {} bytes", report.freed);
            println!("Held in quarantine: {} bytes", report.quarantined);
            return Ok(report.is_complete());
        }
        Command::Restore { id: Some(id), to } => {
            recover(&journal)?;
            let to = to.map(std::path::absolute).transpose()?;
            println!(
                "restored  {}",
                shown(&restore(&journal, id, to.as_deref())?)
            );
        }
        Command::Restore { id: None, .. } => {
            recover(&journal)?;
            for entry in journal.entries()? {
                if entry.state == reforged_core::State::Done && entry.stored.is_some() {
                    println!(
                        "{:>6}  {:>14}  {}",
                        entry.id,
                        entry.size,
                        shown(&entry.source)
                    );
                }
            }
        }
    }
    Ok(true)
}

/// The app never runs as administrator; privileged actions go through the helper.
fn is_admin() -> bool {
    #[cfg(unix)]
    return rustix::process::geteuid().is_root();
    #[cfg(not(unix))]
    false
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    if is_admin() {
        eprintln!("Do not run fileforge as root.");
        return ExitCode::FAILURE;
    }
    match run(cli.command) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(2),
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
