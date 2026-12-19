//! Everything the window can ask for, as plain calls. No UI code here, so it can be tested.

mod advice;
mod clean;
mod files;
mod history;
mod settings;
mod system;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use reforged_core::system::{Host, RealHost};
use reforged_core::{
    Cancel, Env, Finding, Journal, Organizer, Os, Plan, Policy, Settings, WatchService,
    mount_points,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

pub use advice::{KeyStore, Keychain};
pub use reforged_advisor::external::AiError;

pub type Result<T = Value> = std::result::Result<T, String>;

pub(crate) fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// One required parameter of a call.
pub(crate) fn arg<T: DeserializeOwned>(params: &Value, name: &str) -> Result<T> {
    serde_json::from_value(params.get(name).cloned().unwrap_or(Value::Null))
        .map_err(|e| format!("{name}: {e}"))
}

#[derive(Default)]
pub(crate) struct State {
    pub findings: Vec<Finding>,
    pub commands: Vec<reforged_core::PlannedCommand>,
    /// The plan on screen. Applying takes it, so it cannot run twice.
    pub plan: Option<Plan>,
    pub organizer: Organizer,
    /// Paths shown by the last scan or search; only these can be picked.
    pub listed: std::collections::HashSet<PathBuf>,
    pub groups: Vec<reforged_core::Group>,
    pub prepared: Option<(reforged_advisor::external::Prepared, Vec<usize>)>,
    pub watch: Option<WatchService>,
}

pub struct Service {
    data: PathBuf,
    env: Env,
    os: Os,
    host: Box<dyn Host + Send + Sync>,
    keys: Box<dyn KeyStore + Send + Sync>,
    /// Mount points below these are never crossed.
    mounts: Vec<PathBuf>,
    pub(crate) state: Mutex<State>,
    /// Stops the one long task that may be running.
    cancel: Mutex<Cancel>,
}

impl Service {
    pub fn system() -> Result<Self> {
        let home = dirs::home_dir().ok_or("no home folder")?;
        let data = match std::env::var_os("FILEFORGE_DATA") {
            Some(dir) => dir.into(),
            None => dirs::data_local_dir()
                .ok_or("no data folder on this system")?
                .join("fileforge-reforged"),
        };
        Self::new(
            data,
            Env::system(&home),
            Box::new(RealHost),
            Box::new(Keychain),
        )
    }

    pub fn new(
        data: PathBuf,
        env: Env,
        host: Box<dyn Host + Send + Sync>,
        keys: Box<dyn KeyStore + Send + Sync>,
    ) -> Result<Self> {
        let journal = Journal::open(&data).map_err(text)?;
        reforged_core::recover(&journal).map_err(text)?;
        let service = Self {
            data: journal.dir().to_path_buf(),
            env,
            os: Os::current(),
            host,
            keys,
            mounts: mount_points(),
            state: Mutex::default(),
            cancel: Mutex::default(),
        };
        service.restart_watch(&service.settings());
        Ok(service)
    }

    pub(crate) fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn settings(&self) -> Settings {
        Settings::load(&self.data.join("settings.json")).unwrap_or_default()
    }

    pub(crate) fn journal(&self) -> Result<Journal> {
        Journal::open(&self.data).map_err(text)
    }

    /// The app's own data is always protected, as are the person's exclusions.
    pub(crate) fn policy(&self) -> Policy {
        let mut excluded = self.settings().exclusions.paths;
        excluded.push(self.data.clone());
        Policy::new(&self.env.home, &excluded)
    }

    pub(crate) fn data(&self) -> &Path {
        &self.data
    }

    /// A fresh token for a task that can be stopped.
    pub(crate) fn begin(&self) -> Cancel {
        let token = Cancel::default();
        *self.cancel.lock().unwrap_or_else(|e| e.into_inner()) = token.clone();
        token
    }

    pub fn call(&self, method: &str, params: &Value) -> Result {
        match method {
            "cancel" => {
                self.cancel
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .cancel();
                Ok(Value::Null)
            }
            "summary" => self.summary(),
            "analyze" => self.analyze(),
            "plan" => self.plan(arg(params, "ids")?, arg(params, "actions")?),
            "apply" => self.apply(arg(params, "hash")?),
            "scan" => self.scan(arg(params, "root")?),
            "scan.plan" => self.plan_paths(arg(params, "paths")?),
            "duplicates" => self.duplicates(arg(params, "root")?),
            "duplicates.plan" => self.duplicates_plan(arg(params, "keep")?),
            "files" => self.files(params),
            "organize.preview" => self.organize_preview(params),
            "organize.apply" => self.organize_apply(params),
            "empty.plan" => self.empty_plan(arg(params, "root")?),
            "rules" => self
                .rules()
                .and_then(|r| serde_json::to_value(r).map_err(text)),
            "rules.save" => self.save_rules(arg(params, "rules")?),
            "watch" => Ok(self.watch_status()),
            "watch.stop" => {
                self.stop_watch();
                Ok(self.watch_status())
            }
            "watch.start" => {
                self.restart_watch(&self.settings());
                Ok(self.watch_status())
            }
            "startup" => self.startup(),
            "startup.set" => self.set_startup(arg(params, "id")?, arg(params, "enabled")?),
            "programs" => self.programs(),
            "programs.uninstall" => self.uninstall(arg(params, "name")?),
            "history" => self.history(),
            "restore" => self.restore(arg(params, "id")?),
            "undo" => self.undo(arg(params, "plan")?),
            "purge" => self.purge(arg(params, "ids")?),
            "export" => self.export(
                arg(params, "kind")?,
                arg(params, "to")?,
                arg(params, "root")?,
            ),
            "settings" => self.settings_view(),
            "settings.save" => self.save_settings(arg(params, "settings")?),
            "settings.reset" => self.save_settings(Default::default()),
            "profiles" => Ok(json!(self.profiles().list())),
            "profiles.save" => self.save_profile(arg(params, "name")?),
            "profiles.load" => self.load_profile(arg(params, "name")?),
            "profiles.delete" => self.delete_profile(arg(params, "name")?),
            "profiles.export" => self.export_profile(arg(params, "name")?, arg(params, "to")?),
            "profiles.import" => self.import_profile(arg(params, "from")?),
            "ai" => self.ai(),
            "ai.save" => self.save_ai(arg(params, "settings")?),
            "ai.key" => self.set_key(arg(params, "key")?),
            "ai.skill.import" => self.import_skill(arg(params, "folder")?),
            "ai.preview" => self.ai_preview(arg(params, "ids")?),
            "ai.send" => self.ai_send(),
            "explain" => self.explain(arg(params, "path")?),
            _ => Err(format!("unknown call: {method}")),
        }
    }
}
