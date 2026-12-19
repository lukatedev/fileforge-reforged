mod acceptance;
mod release;
mod secrets;
mod train;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn output(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program)
        .args(args)
        .current_dir(root())
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("{program} {}: {}", args.join(" "), err.trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// pnpm may be a `.cmd` shim on Windows or a script without an interpreter line elsewhere,
/// and `Command` runs neither on its own.
pub fn pnpm() -> Command {
    if cfg!(windows) {
        return Command::new("pnpm.cmd");
    }
    let mut shell = Command::new("sh");
    shell.args(["-c", "exec pnpm \"$@\"", "pnpm"]);
    shell
}

fn run(dir: &Path, program: &str, args: &[&str]) -> Result<(), String> {
    println!("== {program} {}", args.join(" "));
    let mut command = match program {
        "pnpm" => pnpm(),
        _ => Command::new(program),
    };
    let status = command
        .args(args)
        .current_dir(dir)
        .status()
        .map_err(|e| format!("{program}: {e}"))?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("{program} {} failed", args.join(" ")))
}

fn verify() -> bool {
    let root = root();
    let mut steps: Vec<(&str, Result<(), String>)> = vec![
        ("fmt", run(&root, "cargo", &["fmt", "--all", "--check"])),
        (
            "clippy",
            run(
                &root,
                "cargo",
                &[
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--locked",
                    "--",
                    "-D",
                    "warnings",
                ],
            ),
        ),
        ("deny", run(&root, "cargo", &["deny", "check"])),
    ];

    let ui = root.join("apps/desktop");
    if ui.join("package.json").exists() {
        for (name, args) in [
            ("ui install", &["install", "--frozen-lockfile"][..]),
            ("ui check", &["check"][..]),
            ("ui build", &["build"][..]),
        ] {
            steps.push((name, run(&ui, "pnpm", args)));
        }
    }

    steps.push(("secrets", secrets::check()));
    steps.push(("tests and acceptance", acceptance::check()));

    println!("\n== summary");
    let mut ok = true;
    for (name, result) in &steps {
        match result {
            Ok(()) => println!("ok    {name}"),
            Err(e) => {
                ok = false;
                println!("FAIL  {name}: {e}");
            }
        }
    }
    println!("VERIFY: {}", if ok { "PASS" } else { "FAIL" });
    ok
}

fn main() -> ExitCode {
    let ok = match std::env::args().nth(1).as_deref() {
        Some("verify") => verify(),
        Some("release-check") => release::check(),
        Some("train") => train::run().map_err(|e| eprintln!("{e}")).is_ok(),
        _ => {
            eprintln!("usage: cargo xtask <verify|release-check|train>");
            false
        }
    };
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
