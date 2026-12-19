use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use reforged_core::{
    Action, Journal, Level, Plan, Policy, Request, ScanOptions, Status, apply, fingerprint,
    mount_points, recover, restore, scan,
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
    /// Write a plan to move items to quarantine; nothing changes yet
    Plan {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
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

fn run(command: Command) -> Result<bool> {
    let home = dirs::home_dir().ok_or("no home folder")?;
    let journal = Journal::open(&data_dir()?)?;
    let policy = Policy::new(&home, std::slice::from_ref(&journal.dir().to_path_buf()));
    let mounts = mount_points();
    match command {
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
                    let print = fingerprint(&path, &policy, &mounts)?;
                    println!(
                        "{:?}: not in the catalog, your call. {} bytes, {} entries. Can be restored from quarantine.",
                        Level::Review,
                        print.size,
                        print.entries
                    );
                }
            }
        }
        Command::Plan { paths, out } => {
            let requests = paths
                .into_iter()
                .map(|path| {
                    Ok(Request {
                        path: std::path::absolute(path)?,
                        action: Action::Quarantine,
                        level: Level::Review,
                    })
                })
                .collect::<std::io::Result<_>>()?;
            let plan = Plan::build(requests, &policy, &mounts)?;
            std::fs::write(&out, serde_json::to_vec_pretty(&plan)?)?;
            for item in plan.items() {
                println!("quarantine  {}", shown(&item.path));
            }
            println!("Freed: {} bytes", plan.freed_bytes());
            println!("Held in quarantine: {} bytes", plan.quarantined_bytes());
            println!("Hash: {}", plan.hash());
        }
        Command::Apply { plan, confirm } => {
            let plan: Plan = serde_json::from_slice(&std::fs::read(plan)?)?;
            recover(&journal)?;
            let report = apply(&plan, &confirm, &policy, &mounts, &journal)?;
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
