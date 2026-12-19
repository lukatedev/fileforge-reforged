use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

use serde::Deserialize;

#[derive(Deserialize)]
pub struct Manifest {
    /// Last phase being closed; criteria due up to it must pass.
    pub phase: u8,
    pub criteria: BTreeMap<String, Criterion>,
}

#[derive(Deserialize)]
pub struct Criterion {
    pub phase: u8,
    /// Test function names from `cargo test`, or browser test titles as `snake_case`.
    #[serde(default)]
    pub tests: Vec<String>,
    /// CI jobs that prove what cannot run on this machine.
    #[serde(default)]
    pub ci: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Outcome {
    Passed,
    Failed,
    Ignored,
}

pub fn required_ids() -> impl Iterator<Item = String> {
    let a = (1..=22).map(|n| format!("A{n:02}"));
    a.chain((1..=15).map(|n| format!("R{n:02}")))
}

pub fn load() -> Result<Manifest, String> {
    let path = crate::root().join("docs/acceptance.toml");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("acceptance.toml: {e}"))?;
    toml::from_str(&text).map_err(|e| format!("acceptance.toml: {e}"))
}

/// Parses a libtest result line into the bare function name and its outcome.
fn parse_line(line: &str) -> Option<(&str, Outcome)> {
    let (name, result) = line.strip_prefix("test ")?.split_once(" ... ")?;
    let name = name.strip_suffix(" - should panic").unwrap_or(name);
    let outcome = match result.split(',').next()? {
        "ok" => Outcome::Passed,
        "ignored" => Outcome::Ignored,
        _ => Outcome::Failed,
    };
    Some((name.rsplit("::").next()?, outcome))
}

/// Runs one test command, echoing it and collecting libtest-style result lines.
fn collect(command: &mut Command, results: &mut BTreeMap<String, Outcome>) -> Result<bool, String> {
    let mut child = command
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{command:?}: {e}"))?;
    let stdout = child.stdout.take().ok_or("tests: no stdout")?;
    for line in BufReader::new(stdout).lines() {
        let line = line.map_err(|e| e.to_string())?;
        println!("{line}");
        if let Some((name, outcome)) = parse_line(&line) {
            // Same name in two places: the worst outcome wins.
            let entry = results.entry(name.to_string()).or_insert(outcome);
            if outcome != Outcome::Passed {
                *entry = outcome;
            }
        }
    }
    Ok(child.wait().map_err(|e| e.to_string())?.success())
}

fn run_tests() -> Result<(BTreeMap<String, Outcome>, bool), String> {
    let mut results = BTreeMap::new();
    println!("== cargo test --workspace");
    let mut cargo = Command::new("cargo");
    cargo
        .args(["test", "--workspace", "--locked", "--no-fail-fast"])
        .current_dir(crate::root());
    let mut ok = collect(&mut cargo, &mut results)?;
    let ui = crate::root().join("apps/desktop");
    if ui.join("playwright.config.ts").exists() {
        println!("== pnpm e2e");
        let mut browser = crate::pnpm();
        browser.arg("e2e").current_dir(ui);
        ok &= collect(&mut browser, &mut results)?;
    }
    Ok((results, ok))
}

/// Returns the problems found; an empty list means the manifest holds.
fn evaluate(manifest: &Manifest, results: &BTreeMap<String, Outcome>) -> Vec<String> {
    let mut problems = Vec::new();
    for id in required_ids() {
        let Some(criterion) = manifest.criteria.get(&id) else {
            problems.push(format!("{id} is missing from acceptance.toml"));
            continue;
        };
        let due = criterion.phase <= manifest.phase;
        if due && criterion.tests.is_empty() && criterion.ci.is_empty() {
            problems.push(format!("{id} has no test"));
            continue;
        }
        for test in &criterion.tests {
            match results.get(test) {
                Some(Outcome::Passed) => {}
                Some(outcome) => problems.push(format!("{id}: {test} {outcome:?}")),
                None => problems.push(format!("{id}: {test} does not exist")),
            }
        }
        let state = match (due, criterion.tests.is_empty(), criterion.ci.is_empty()) {
            (false, true, true) => "PENDING",
            (_, _, false) => "CI",
            _ if problems.iter().any(|p| p.starts_with(&id)) => "FAIL",
            _ => "PASS",
        };
        println!("{id} {state}");
    }
    problems
}

pub fn check() -> Result<(), String> {
    let manifest = load()?;
    let (results, tests_ok) = run_tests()?;
    let mut problems = evaluate(&manifest, &results);
    if !tests_ok {
        problems.push("a test command failed".into());
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(phase: u8) -> Manifest {
        let criteria = required_ids()
            .map(|id| {
                let c = Criterion {
                    phase: 1,
                    tests: vec!["t".into()],
                    ci: vec![],
                };
                (id, c)
            })
            .collect();
        Manifest { phase, criteria }
    }

    fn results(outcome: Outcome) -> BTreeMap<String, Outcome> {
        BTreeMap::from([("t".to_string(), outcome)])
    }

    #[test]
    fn fails_on_missing_criterion() {
        let mut m = manifest(1);
        m.criteria.remove("A07");
        assert_eq!(evaluate(&m, &results(Outcome::Passed)).len(), 1);
    }

    #[test]
    fn fails_on_absent_ignored_or_failed_test() {
        let m = manifest(1);
        assert!(!evaluate(&m, &BTreeMap::new()).is_empty());
        assert!(!evaluate(&m, &results(Outcome::Ignored)).is_empty());
        assert!(!evaluate(&m, &results(Outcome::Failed)).is_empty());
        assert!(evaluate(&m, &results(Outcome::Passed)).is_empty());
    }

    #[test]
    fn fails_on_due_criterion_without_tests() {
        let mut m = manifest(1);
        m.criteria.get_mut("R01").unwrap().tests.clear();
        assert_eq!(evaluate(&m, &results(Outcome::Passed)), ["R01 has no test"]);
        m.phase = 0;
        assert!(evaluate(&m, &results(Outcome::Passed)).is_empty());
    }

    #[test]
    fn parses_libtest_lines() {
        let line = "test a::b::name - should panic ... ok";
        assert_eq!(parse_line(line), Some(("name", Outcome::Passed)));
        assert_eq!(
            parse_line("test x ... ignored, slow"),
            Some(("x", Outcome::Ignored))
        );
        assert_eq!(parse_line("test result: ok. 1 passed"), None);
    }
}
