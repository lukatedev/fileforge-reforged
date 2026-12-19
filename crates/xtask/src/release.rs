use sha2::{Digest, Sha256};

use crate::{acceptance, output, root};

const REPO: &str = "lukatedev/fileforge-reforged";
const ASSET_SUFFIXES: [&str; 6] = [
    ".deb",
    ".rpm",
    ".AppImage",
    "-setup.exe",
    "_aarch64.dmg",
    "_x64.dmg",
];

fn gh_json(args: &[&str]) -> Result<serde_json::Value, String> {
    serde_json::from_str(&output("gh", args)?).map_err(|e| e.to_string())
}

fn run_checks(tag: &str) -> Result<(), String> {
    let manifest = acceptance::load()?;
    if manifest.phase < 7 {
        return Err(format!(
            "acceptance.toml is at phase {}, release needs 7",
            manifest.phase
        ));
    }

    let repo = gh_json(&["repo", "view", REPO, "--json", "visibility"])?;
    if repo["visibility"] != "PUBLIC" {
        return Err("repository is not public".into());
    }

    let sha = output("git", &["rev-list", "-n", "1", tag])?;
    let sha = sha.trim();
    let runs = gh_json(&[
        "run",
        "list",
        "-R",
        REPO,
        "--commit",
        sha,
        "--json",
        "workflowName,conclusion",
    ])?;
    let runs = runs.as_array().ok_or("unexpected run list")?;
    for workflow in ["CI", "Release"] {
        let green = runs
            .iter()
            .any(|r| r["workflowName"] == workflow && r["conclusion"] == "success");
        if !green {
            return Err(format!("no green {workflow} run for {tag}"));
        }
    }

    let release = gh_json(&[
        "release",
        "view",
        tag,
        "-R",
        REPO,
        "--json",
        "isDraft,assets",
    ])?;
    if release["isDraft"] != false {
        return Err("release is a draft".into());
    }
    let names: Vec<&str> = release["assets"]
        .as_array()
        .ok_or("release has no assets")?
        .iter()
        .filter_map(|a| a["name"].as_str())
        .collect();
    for suffix in ASSET_SUFFIXES {
        if !names.iter().any(|n| n.ends_with(suffix)) {
            return Err(format!("missing asset *{suffix}"));
        }
    }
    if !names.contains(&"SHA256SUMS") || !names.iter().any(|n| n.ends_with(".spdx.json")) {
        return Err("missing SHA256SUMS or SBOM".into());
    }

    let dir = root().join("target/release-check");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dir_arg = dir.to_string_lossy().into_owned();
    output(
        "gh",
        &["release", "download", tag, "-R", REPO, "-D", &dir_arg],
    )?;
    let sums = std::fs::read_to_string(dir.join("SHA256SUMS")).map_err(|e| e.to_string())?;
    for name in names.iter().filter(|n| **n != "SHA256SUMS") {
        let listed = sums.lines().find_map(|l| {
            let (hash, file) = l.split_once("  ")?;
            (file == *name).then_some(hash)
        });
        let bytes = std::fs::read(dir.join(name)).map_err(|e| e.to_string())?;
        let actual: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if listed != Some(actual.as_str()) {
            return Err(format!("checksum mismatch or missing: {name}"));
        }
    }
    Ok(())
}

pub fn check() -> bool {
    let tag = concat!("v", env!("CARGO_PKG_VERSION"));
    match run_checks(tag) {
        Ok(()) => {
            println!("RELEASE_CHECK: PASS {tag}");
            true
        }
        Err(e) => {
            println!("{e}\nRELEASE_CHECK: FAIL {tag}");
            false
        }
    }
}
