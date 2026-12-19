//! Space, duplicates, organizing and watching.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use reforged_core::{
    Catalog, DuplicateFinder, FileInfo, Filter, Level, Organize, Plan, Request, Rule, ScanOptions,
    Settings, WatchService, collect, empty_folders, preview, resolve, scan,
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
        let shown = children.iter().take(200).map(|(p, _)| (*p).clone());
        self.state().listed = shown
            .chain(found.largest.iter().map(|(_, p)| p.clone()))
            .collect();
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

    /// Every file below `root` that may be worked on, and what could not be read.
    pub(crate) fn listing(&self, root: &Path) -> Result<(Vec<FileInfo>, Vec<PathBuf>)> {
        let settings = self.settings();
        let (files, errors) =
            collect(root, &Catalog::builtin(), &settings, &self.begin()).map_err(text)?;
        Ok((files, errors.into_iter().map(|e| e.path).collect()))
    }

    /// The files of a folder that match what the person asked for, and the totals per category.
    pub(crate) fn files(&self, params: &Value) -> Result {
        let root: PathBuf = arg(params, "root")?;
        let word = |name| arg::<Option<String>>(params, name).map(|v| v.filter(|v| !v.is_empty()));
        let mb = |name| arg::<Option<u64>>(params, name).map(|v| v.map(|v| v * 1024 * 1024));
        let days = arg::<Option<u64>>(params, "older_days")?;
        let tag = word("tag")?;
        let tagged = |name| (tag.as_deref() == Some(name)).then_some(true);
        let filter = Filter {
            name: word("name")?,
            extension: word("extension")?,
            category: word("category")?,
            min_size: mb("min_mb")?,
            max_size: mb("max_mb")?,
            before: days.and_then(|d| {
                SystemTime::now().checked_sub(Duration::from_secs(d.saturating_mul(86_400)))
            }),
            screenshot: tagged("screenshot"),
            meme: tagged("meme"),
            large: tagged("large"),
            ..Filter::default()
        };
        let level: Option<Level> = arg(params, "level")?;
        let policy = self.policy();
        let (all, unreadable) = self.listing(&root)?;
        let mut categories: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
        for file in &all {
            let total = categories.entry(&file.category).or_default();
            total.0 += file.size;
            total.1 += 1;
        }
        let mut found: Vec<_> = all
            .iter()
            .filter(|f| filter.matches(f))
            .filter(|f| level.is_none_or(|l| policy.level(&f.path) == l))
            .collect();
        found.sort_by_key(|f| std::cmp::Reverse(f.size));
        let matches = found.len();
        found.truncate(500);
        self.state().listed = found.iter().map(|f| f.path.clone()).collect();
        Ok(json!({
            "matches": matches,
            "categories": categories.iter().map(|(name, (size, count))| {
                json!({ "name": name, "size": size, "count": count })
            }).collect::<Vec<_>>(),
            "files": found.iter().map(|f| json!({
                "path": f.path, "size": f.size, "level": policy.level(&f.path), "category": f.category,
            })).collect::<Vec<_>>(),
            "unreadable": unreadable,
        }))
    }

    /// Items the person picked from what was just listed go to quarantine.
    pub(crate) fn plan_paths(&self, paths: Vec<PathBuf>) -> Result {
        if !paths.iter().all(|p| self.state().listed.contains(p)) {
            return Err("scan again: that item is not in the current results".into());
        }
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

    /// `keep` names the copies the person chose instead of the configured one.
    pub(crate) fn duplicates_plan(&self, keep: Option<Vec<PathBuf>>) -> Result {
        let settings = self.settings();
        let mut groups = self.state().groups.clone();
        for group in &mut groups {
            group.chosen = group
                .files
                .iter()
                .map(|f| &f.path)
                .find(|p| keep.iter().flatten().any(|k| k == *p))
                .cloned();
        }
        let plan = resolve(&groups, &settings, &self.policy()).map_err(text)?;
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
        shown["source"] = json!(request.source);
        shown["destination"] = json!(request.destination);
        shown["auto"] = json!(request.auto);
        self.state().organizer.hold(request, previewed.plan);
        Ok(shown)
    }

    /// `params` carries what the window shows now; a preview of anything else is refused.
    pub(crate) fn organize_apply(&self, params: &Value) -> Result {
        let request = Organize {
            source: arg(params, "source")?,
            destination: arg(params, "destination")?,
            auto: arg(params, "auto")?,
        };
        let hash: String = arg(params, "hash")?;
        let journal = self.journal()?;
        let policy = self.policy();
        let mut state = self.state();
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
