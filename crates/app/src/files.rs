//! Space, duplicates, organizing and watching.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use reforged_core::{
    Catalog, DuplicateFinder, Organize, Plan, Request, Rule, ScanOptions, Settings, WatchService,
    empty_folders, preview, resolve, scan,
};
use serde_json::{Value, json};

use crate::{Result, Service, arg, text};

impl Service {
    pub(crate) fn scan(&self, root: PathBuf) -> Result {
        let options = ScanOptions {
            skip: self.mounts.clone(),
            cancel: self.begin(),
            largest: 100,
        };
        let found = scan(&root, &options).map_err(text)?;
        let policy = self.policy();
        let mut children: Vec<_> = found.children.iter().collect();
        children.sort_by_key(|(_, c)| std::cmp::Reverse(c.size));
        let entry = |path: &PathBuf, size: u64| json!({ "path": path, "size": size, "level": policy.level(path), "folder": path.is_dir() });
        Ok(json!({
            "root": root,
            "size": found.size,
            "files": found.files,
            "children": children.iter().take(200).map(|(p, c)| entry(p, c.size)).collect::<Vec<_>>(),
            "largest": found.largest.iter().map(|(size, p)| entry(p, *size)).collect::<Vec<_>>(),
            "unreadable": found.errors.iter().map(|e| &e.path).collect::<Vec<_>>(),
            "cancelled": found.cancelled,
        }))
    }

    /// Large files the person picked go to quarantine.
    pub(crate) fn plan_paths(&self, paths: Vec<PathBuf>) -> Result {
        let requests = paths.into_iter().map(Request::quarantine).collect();
        self.hold(Plan::build(requests, &self.policy(), &self.mounts).map_err(text)?)
    }

    pub(crate) fn duplicates(&self, root: PathBuf) -> Result {
        let settings = self.settings();
        let finder = DuplicateFinder {
            cancel: self.begin(),
            progress: None,
        };
        let groups = finder
            .find(&root, &Catalog::builtin(), &settings)
            .map_err(text)?;
        let rows: Vec<Value> = groups
            .iter()
            .map(|g| {
                let keeper = g.keeper(settings.keep);
                json!({
                    "size": g.size,
                    "reclaimable": g.reclaimable(),
                    "files": g.files.iter().map(|f| json!({
                        "path": f.path, "keep": f.path == keeper.path,
                    })).collect::<Vec<_>>(),
                })
            })
            .collect();
        self.state().groups = groups;
        Ok(json!({ "groups": rows, "cancelled": finder.cancel.is_cancelled() }))
    }

    pub(crate) fn duplicates_plan(&self) -> Result {
        let settings = self.settings();
        let plan = resolve(&self.state().groups, &settings, &self.policy()).map_err(text)?;
        self.hold(plan)
    }

    pub(crate) fn organize_preview(&self, params: &Value) -> Result {
        let request = Organize {
            source: arg(params, "source")?,
            destination: arg(params, "destination")?,
            auto: arg(params, "auto")?,
        };
        let mut settings = self.settings();
        let previewed = preview(
            &request,
            &Catalog::builtin(),
            &settings,
            &self.rules()?,
            &self.policy(),
            &self.begin(),
        )
        .map_err(text)?;
        settings.remember(&request.source);
        settings
            .save(&self.data().join("settings.json"))
            .map_err(text)?;
        let mut shown = crate::clean::view(&previewed.plan);
        shown["skipped"] = json!(previewed.skipped);
        let mut state = self.state();
        state.organizer.hold(request.clone(), previewed.plan);
        state.organize = Some(request);
        Ok(shown)
    }

    pub(crate) fn organize_apply(&self, hash: String) -> Result {
        let journal = self.journal()?;
        let policy = self.policy();
        let mut state = self.state();
        let request = state.organize.take().ok_or("there is no preview")?;
        let report = state
            .organizer
            .apply(&request, &hash, &policy, &journal)
            .map_err(text)?;
        let done = report
            .outcomes
            .iter()
            .filter(|o| o.status == reforged_core::Status::Done)
            .count();
        Ok(json!({ "plan": hash, "done": done, "total": report.outcomes.len() }))
    }

    pub(crate) fn empty_plan(&self, root: PathBuf) -> Result {
        let plan = empty_folders(&root, &self.settings(), &self.policy()).map_err(text)?;
        self.hold(plan)
    }

    pub(crate) fn rules(&self) -> Result<Vec<Rule>> {
        match std::fs::read(self.data().join("rules.json")) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(text(e)),
        }
    }

    pub(crate) fn save_rules(&self, rules: Vec<Rule>) -> Result {
        let bytes = serde_json::to_vec_pretty(&rules).map_err(text)?;
        std::fs::write(self.data().join("rules.json"), bytes).map_err(text)?;
        self.restart_watch(&self.settings());
        Ok(json!(rules))
    }

    pub(crate) fn stop_watch(&self) {
        if let Some(watch) = &mut self.state().watch {
            watch.stop();
        }
    }

    pub(crate) fn restart_watch(&self, settings: &Settings) {
        self.stop_watch();
        let started = match settings.watches.is_empty() {
            true => None,
            false => WatchService::start(
                settings,
                self.rules().unwrap_or_default(),
                self.policy(),
                self.data(),
                Duration::from_secs(5),
            )
            .ok(),
        };
        self.state().watch = started;
    }

    pub(crate) fn watch_status(&self) -> Value {
        let status = self
            .state()
            .watch
            .as_ref()
            .map(|w| w.status())
            .unwrap_or_default();
        let folders: BTreeMap<_, _> = self
            .settings()
            .watches
            .into_iter()
            .map(|w| (w.folder, w.destination))
            .collect();
        json!({
            "running": status.running,
            "processed": status.processed,
            "error": status.last_error,
            "folders": folders,
        })
    }
}
