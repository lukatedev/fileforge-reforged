use std::time::{SystemTime, UNIX_EPOCH};

use reforged_core::programs::installed_names;
use reforged_core::system::{available, run_commands};
use reforged_core::{
    Action, Detection, Level, Plan, Request, Status, apply_with, cleanup_rules, command_texts,
};
use serde_json::{Value, json};

use crate::{Result, Service, text};

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// What the person confirms: every item, the space really freed and the hash.
pub(crate) fn view(plan: &Plan) -> Value {
    json!({
        "hash": plan.hash(),
        "items": plan.items().iter().map(|i| json!({
            "path": i.path,
            "action": match i.action {
                Action::Delete => "delete",
                Action::Quarantine => "quarantine",
                Action::Move => "move",
                Action::Copy => "copy",
                Action::Command => "command",
            },
            "size": i.fingerprint.size,
            "destination": i.destination,
        })).collect::<Vec<_>>(),
        "commands": plan.commands().iter().map(|c| json!({
            "id": c.id, "targets": c.targets, "privileged": c.privileged,
        })).collect::<Vec<_>>(),
        "freed": plan.freed_bytes(),
        "quarantined": plan.quarantined_bytes(),
    })
}

impl Service {
    pub(crate) fn summary(&self) -> Result {
        let disks: Vec<Value> = sysinfo::Disks::new_with_refreshed_list()
            .iter()
            .filter(|d| d.total_space() > 0)
            .map(|d| {
                json!({
                    "mount": d.mount_point(),
                    "total": d.total_space(),
                    "free": d.available_space(),
                })
            })
            .collect();
        let last = std::fs::read(self.data().join("last.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        Ok(json!({ "disks": disks, "last": last, "home": self.env.home }))
    }

    pub(crate) fn analyze(&self) -> Result {
        let cancel = self.begin();
        let policy = self.policy();
        let installed = installed_names(self.os, &self.env, self.host.as_ref());
        let detection = Detection {
            env: &self.env,
            policy: &policy,
            mounts: &self.mounts,
            installed: &installed,
        };
        let mut findings = Vec::new();
        // Rule by rule, so that stopping keeps what was already found.
        for rule in cleanup_rules(self.os) {
            if cancel.is_cancelled() {
                break;
            }
            for finding in detection.run(std::slice::from_ref(&rule)) {
                let claimed = findings.iter().any(|f: &reforged_core::Finding| {
                    f.path.starts_with(&finding.path) || finding.path.starts_with(&f.path)
                });
                if !claimed {
                    findings.push(finding);
                }
            }
        }
        // Protected residue with nothing in it is only noise.
        findings.retain(|f| f.level != Level::Protected || f.size > 0);
        findings.sort_by_key(|f| std::cmp::Reverse(f.size));
        let commands = match cancel.is_cancelled() {
            true => Vec::new(),
            false => available(self.os, self.host.as_ref()),
        };
        let rules = cleanup_rules(self.os);
        let language = self.settings().language;
        let spanish = language == reforged_core::Language::Es;
        let rows: Vec<Value> = findings
            .iter()
            .enumerate()
            .map(|(id, f)| {
                let rule = rules.iter().find(|r| r.id == f.rule);
                let words = rule.map(|r| if spanish { &r.es } else { &r.en });
                json!({
                    "id": id,
                    "area": f.area,
                    "path": f.path,
                    "size": f.size,
                    "entries": f.entries,
                    "level": f.level,
                    "title": words.map(|w| &w.title),
                    "explain": words.map(|w| &w.explain),
                    "regenerate": words.map(|w| &w.regenerate),
                    "reason": f.reason,
                    "blocked": f.blocked_by,
                })
            })
            .collect();
        let texts = command_texts();
        let actions: Vec<Value> = commands
            .iter()
            .map(|c| {
                let words = texts
                    .get(&c.id)
                    .map(|t| if spanish { &t.es } else { &t.en });
                json!({
                    "id": c.id,
                    "targets": c.targets,
                    "privileged": c.privileged,
                    "title": words.map(|w| &w.title),
                    "explain": words.map(|w| &w.explain),
                })
            })
            .collect();
        let reclaimable: u64 = findings
            .iter()
            .filter(|f| f.level == Level::Safe)
            .map(|f| f.size)
            .sum();
        let cancelled = cancel.is_cancelled();
        if !cancelled {
            let last = json!({ "time": now(), "safe": reclaimable, "count": findings.len() });
            std::fs::write(self.data().join("last.json"), last.to_string()).map_err(text)?;
        }
        let mut state = self.state();
        state.findings = findings;
        state.commands = commands;
        state.plan = None;
        Ok(json!({ "findings": rows, "actions": actions, "cancelled": cancelled }))
    }

    /// Holds a plan for confirmation and returns what it would do.
    pub(crate) fn hold(&self, plan: Plan) -> Result {
        let mut shown = view(&plan);
        let spanish = self.settings().language == reforged_core::Language::Es;
        let texts = command_texts();
        for command in shown["commands"].as_array_mut().into_iter().flatten() {
            if let Some(words) = command["id"].as_str().and_then(|id| texts.get(id)) {
                let words = if spanish { &words.es } else { &words.en };
                command["title"] = json!(words.title);
                command["explain"] = json!(words.explain);
            }
        }
        self.state().plan = Some(plan);
        Ok(shown)
    }

    pub(crate) fn plan(&self, ids: Vec<usize>, actions: Vec<String>) -> Result {
        let (requests, commands) = {
            let state = self.state();
            let requests: Vec<Request> = ids
                .iter()
                .filter_map(|id| state.findings.get(*id)?.request())
                .collect();
            let mut commands = state.commands.clone();
            commands.retain(|c| actions.contains(&c.id));
            (requests, commands)
        };
        let plan = Plan::build(requests, &self.policy(), &self.mounts).map_err(text)?;
        self.hold(plan.with_commands(commands))
    }

    pub(crate) fn apply(&self, hash: String) -> Result {
        let plan = self
            .state()
            .plan
            .take()
            .ok_or("there is no plan to apply")?;
        let cancel = self.begin();
        let journal = self.journal()?;
        let mut report = apply_with(
            &plan,
            &hash,
            &self.policy(),
            &self.mounts,
            &journal,
            &cancel,
            &mut |_, _| Ok(()),
        )
        .map_err(text)?;
        if !report.cancelled {
            let commands = run_commands(&plan, &hash, self.os, self.host.as_ref(), &journal);
            report.outcomes.extend(commands.map_err(text)?.outcomes);
        }
        Ok(json!({
            "plan": plan.hash(),
            "freed": report.freed,
            "quarantined": report.quarantined,
            "cancelled": report.cancelled,
            "outcomes": report.outcomes.iter().map(|o| {
                let (status, why) = match &o.status {
                    Status::Done => ("done", None),
                    Status::Skipped(why) => ("skipped", Some(why)),
                    Status::Failed(why) => ("failed", Some(why)),
                };
                json!({ "path": o.path, "status": status, "why": why })
            }).collect::<Vec<_>>(),
        }))
    }
}
