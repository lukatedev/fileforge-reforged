use std::path::PathBuf;

use reforged_core::{Action, State, expired, export, purge, restore, undo};
use serde_json::{Value, json};

use crate::{Result, Service, text};

impl Service {
    pub(crate) fn history(&self) -> Result {
        let journal = self.journal()?;
        let old: Vec<i64> = expired(&journal, std::time::SystemTime::now())
            .map_err(text)?
            .iter()
            .map(|e| e.id)
            .collect();
        let mut entries = journal.entries().map_err(text)?;
        entries.sort_by_key(|e| std::cmp::Reverse(e.id));
        let rows: Vec<Value> = entries
            .iter()
            .map(|e| {
                json!({
                    "id": e.id,
                    "plan": e.plan,
                    "action": match e.action {
                        Action::Delete => "delete",
                        Action::Quarantine => "quarantine",
                        Action::Move => "move",
                        Action::Copy => "copy",
                        Action::Command => "command",
                    },
                    "state": format!("{:?}", e.state).to_lowercase(),
                    "source": e.source,
                    "size": e.size,
                    "time": e.created,
                    "detail": e.detail,
                    "restorable": e.state == State::Done && e.stored.is_some(),
                    "expired": old.contains(&e.id),
                })
            })
            .collect();
        Ok(json!(rows))
    }

    pub(crate) fn restore(&self, id: i64) -> Result {
        let path = restore(&self.journal()?, id, None).map_err(text)?;
        Ok(json!(path))
    }

    pub(crate) fn undo(&self, plan: String) -> Result {
        let results = undo(&self.journal()?, &plan).map_err(text)?;
        let failed: Vec<String> = results
            .iter()
            .filter_map(|(_, r)| r.as_ref().err().map(ToString::to_string))
            .collect();
        Ok(json!({ "restored": results.len() - failed.len(), "failed": failed }))
    }

    pub(crate) fn purge(&self, ids: Vec<i64>) -> Result {
        let journal = self.journal()?;
        let old = expired(&journal, std::time::SystemTime::now()).map_err(text)?;
        if ids.iter().any(|id| !old.iter().any(|e| e.id == *id)) {
            return Err("only items older than 30 days can be deleted".into());
        }
        Ok(json!(purge(&journal, &ids).map_err(text)?))
    }

    /// Writes a report to a file that does not exist yet.
    pub(crate) fn export(&self, kind: String, to: PathBuf, root: Option<PathBuf>) -> Result {
        let listing = || self.listing(root.as_deref().ok_or("choose a folder")?);
        let body = match kind.as_str() {
            "files.csv" => export::files_csv(&listing()?.0),
            "files.html" => export::files_html("FileForge Reforged", &listing()?.0),
            "history.csv" => export::history_csv(&self.journal()?.entries().map_err(text)?),
            "duplicates.csv" => export::duplicates_csv(&self.state().groups),
            _ => return Err(format!("unknown report: {kind}")),
        };
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&to)
            .map_err(text)?;
        std::io::Write::write_all(&mut file, body.as_bytes()).map_err(text)?;
        Ok(json!(to))
    }
}
