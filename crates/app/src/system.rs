use reforged_core::programs::{installed, open_uninstaller};
use reforged_core::{Os, startup};
use serde_json::{Value, json};

use crate::{Result, Service, text};

impl Service {
    pub(crate) fn startup(&self) -> Result {
        let mut entries = startup::file_entries(&self.env, self.os);
        if self.os == Os::Windows {
            entries.extend(startup::tasks(self.host.as_ref()).map_err(text)?);
            #[cfg(windows)]
            entries.extend(
                startup::registry::entries(&startup::registry::Keys::current_user())
                    .map_err(text)?,
            );
        }
        let rows: Vec<Value> = entries
            .iter()
            .map(|e| json!({ "id": e.id, "name": e.name, "enabled": e.enabled }))
            .collect();
        Ok(json!(rows))
    }

    pub(crate) fn set_startup(&self, id: String, enabled: bool) -> Result {
        match id.split_once(':').map(|(kind, _)| kind) {
            Some("task") => {
                startup::set_task_enabled(self.host.as_ref(), &id, enabled).map_err(text)?
            }
            #[cfg(windows)]
            Some("registry") => startup::registry::set_enabled(
                &startup::registry::Keys::current_user(),
                &id,
                enabled,
            )
            .map_err(text)?,
            _ => startup::set_file_enabled(&self.env, self.os, &id, enabled).map_err(text)?,
        }
        self.startup()
    }

    pub(crate) fn programs(&self) -> Result {
        let programs = installed(self.os, &self.env, self.host.as_ref()).map_err(text)?;
        let rows: Vec<Value> = programs
            .iter()
            .map(|p| {
                json!({ "name": p.name, "version": p.version, "size": p.size, "uninstall": p.uninstall })
            })
            .collect();
        Ok(json!(rows))
    }

    /// Windows opens the program's own uninstaller; elsewhere the person runs what is shown.
    pub(crate) fn uninstall(&self, name: String) -> Result {
        let programs = installed(self.os, &self.env, self.host.as_ref()).map_err(text)?;
        let program = programs
            .iter()
            .find(|p| p.name == name)
            .ok_or("not installed")?;
        open_uninstaller(program).map_err(text)?;
        Ok(Value::Null)
    }
}
