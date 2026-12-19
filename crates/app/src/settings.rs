use std::path::PathBuf;

use reforged_core::{Profiles, Settings};
use serde_json::json;

use crate::{Result, Service, text};

impl Service {
    pub(crate) fn profiles(&self) -> Profiles {
        Profiles::new(self.data().join("profiles"))
    }

    pub(crate) fn settings_view(&self) -> Result {
        Ok(json!(self.settings()))
    }

    pub(crate) fn save_settings(&self, settings: Settings) -> Result {
        let policy = self.policy();
        for watch in &settings.watches {
            // A watch moves files without asking, so it may not cover the home or anything protected.
            // Resolved first: a link or a short Windows name must not hide the home folder.
            let folder =
                std::fs::canonicalize(&watch.folder).unwrap_or_else(|_| watch.folder.clone());
            let reason = policy.protection(&folder);
            if let Some(reason) = reason.filter(|r| *r != "personal folder") {
                return Err(format!(
                    "{} cannot be watched: {reason}",
                    watch.folder.display()
                ));
            }
        }
        settings
            .save(&self.data().join("settings.json"))
            .map_err(text)?;
        self.restart_watch(&settings);
        Ok(json!(settings))
    }

    pub(crate) fn save_profile(&self, name: String) -> Result {
        self.profiles()
            .save(&name, &self.settings())
            .map_err(text)?;
        Ok(json!(self.profiles().list()))
    }

    pub(crate) fn load_profile(&self, name: String) -> Result {
        let mut settings = self.profiles().load(&name).map_err(text)?;
        // Switching profiles never starts or changes a watcher.
        let current = self.settings();
        settings.watches = current.watches;
        settings.recent = current.recent;
        self.save_settings(settings)
    }

    pub(crate) fn delete_profile(&self, name: String) -> Result {
        self.profiles().delete(&name).map_err(text)?;
        Ok(json!(self.profiles().list()))
    }

    pub(crate) fn export_profile(&self, name: String, to: PathBuf) -> Result {
        self.profiles().export(&name, &to).map_err(text)?;
        Ok(json!(to))
    }

    pub(crate) fn import_profile(&self, from: PathBuf) -> Result {
        self.profiles().import(&from).map_err(text)?;
        Ok(json!(self.profiles().list()))
    }
}
