//! The local advisor and the optional external one. Advice never changes a plan.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use reforged_advisor::external::{AiSettings, Item, combine, prepare, send};
pub use reforged_advisor::external::{KeyStore, Keychain};
use reforged_advisor::model::{Model, Verdict};
use reforged_advisor::prompt::{Skill, builtin_skills, import_skill, system_prompt};
use reforged_core::Language;
use serde_json::{Value, json};

use crate::{Result, Service, text};

fn verdict(v: Verdict) -> &'static str {
    match v {
        Verdict::Cleanable => "clean",
        Verdict::Review => "review",
        Verdict::Keep => "keep",
        Verdict::Unknown => "unknown",
    }
}

/// `YYYY-MM-DD` from seconds since 1970 (Howard Hinnant's civil-from-days).
fn date(seconds: i64) -> String {
    let z = seconds.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

fn modified(path: &PathBuf) -> i64 {
    std::fs::symlink_metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}

impl Service {
    fn ai_settings(&self) -> AiSettings {
        std::fs::read(self.data().join("ai.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn skills(&self) -> Vec<Skill> {
        let mut skills = builtin_skills();
        let folder = self.data().join("skills");
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            skills.extend(import_skill(&entry.path()).ok());
        }
        skills
    }

    /// Never returns the key, only whether one is stored.
    pub(crate) fn ai(&self) -> Result {
        let skills: Vec<Value> = self
            .skills()
            .iter()
            .map(|s| json!({ "name": s.name, "description": s.description, "body": s.body }))
            .collect();
        let account = self.ai_settings().key_account();
        let key = self.keys.get(&account).map(|k| k.is_some()).map_err(text);
        Ok(json!({
            "settings": self.ai_settings(),
            "base": reforged_advisor::prompt::BASE,
            "skills": skills,
            "hasKey": key.as_ref().is_ok_and(|k| *k),
            "keyError": key.err(),
        }))
    }

    pub(crate) fn save_ai(&self, settings: AiSettings) -> Result {
        let bytes = serde_json::to_vec_pretty(&settings).map_err(text)?;
        std::fs::write(self.data().join("ai.json"), bytes).map_err(text)?;
        self.state().prepared = None;
        self.ai()
    }

    pub(crate) fn set_key(&self, key: String) -> Result {
        let account = self.ai_settings().key_account();
        match key.trim() {
            "" => self.keys.delete(&account),
            key => self.keys.set(&account, key),
        }
        .map_err(text)?;
        self.ai()
    }

    /// Copies only the text of `SKILL.md`; nothing else from the folder.
    pub(crate) fn import_skill(&self, folder: PathBuf) -> Result {
        let skill = import_skill(&folder).map_err(text)?;
        let name: String = skill
            .name
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '-')
            .collect();
        if name.is_empty() || builtin_skills().iter().any(|s| s.name == skill.name) {
            return Err("choose another skill name".into());
        }
        let target = self.data().join("skills").join(name);
        std::fs::create_dir_all(self.data().join("skills")).map_err(text)?;
        std::fs::create_dir(&target).map_err(|_| "a skill with that name is already imported")?;
        std::fs::copy(folder.join("SKILL.md"), target.join("SKILL.md")).map_err(text)?;
        self.ai()
    }

    /// Builds the exact request and shows it. Nothing is sent.
    pub(crate) fn ai_preview(&self, ids: Vec<usize>) -> Result {
        let settings = self.ai_settings();
        let (items, ids): (Vec<Item>, Vec<usize>) = {
            let state = self.state();
            ids.iter()
                .filter_map(|&id| {
                    let f = state.findings.get(id)?;
                    if f.level == reforged_core::Level::Protected {
                        return None;
                    }
                    let item = Item {
                        path: f.path.clone(),
                        is_dir: f.path.is_dir(),
                        size: f.size,
                        modified: date(modified(&f.path)),
                    };
                    Some((item, id))
                })
                .unzip()
        };
        let mut skills = self.skills();
        skills.retain(|s| settings.skills.contains(&s.name));
        let language = match self.settings().language {
            Language::Es => "es",
            Language::En => "en",
        };
        let user = std::env::var("USER")
            .or_else(|_| std::env::var("USERNAME"))
            .unwrap_or_default();
        let names = [user, sysinfo::System::host_name().unwrap_or_default()];
        let prepared = prepare(
            &settings,
            &system_prompt(&settings.additions, &skills),
            language,
            &items,
            &self.env.home,
            &names,
        )
        .map_err(text)?;
        let preview = prepared.preview();
        let sent = ids.len().min(settings.max_items);
        self.state().prepared = Some((prepared, ids));
        Ok(json!({ "preview": preview, "items": sent }))
    }

    pub(crate) fn ai_send(&self) -> Result {
        let (prepared, ids) = self
            .state()
            .prepared
            .take()
            .ok_or("preview the request first")?;
        let account = self.ai_settings().key_account();
        let key = self.keys.get(&account).map_err(text)?;
        let answer = send(&prepared, key, &self.begin()).map_err(text)?;
        let state = self.state();
        let opinions: Vec<Value> = answer
            .opinions
            .iter()
            .filter_map(|o| {
                let id = *ids.get(o.item)?;
                let level = state.findings.get(id)?.level;
                Some(json!({
                    "id": id,
                    "verdict": verdict(o.verdict),
                    "reason": o.reason,
                    "level": combine(level, &[o.verdict]),
                }))
            })
            .collect();
        Ok(json!({ "opinions": opinions, "usage": answer.usage }))
    }

    /// The local model speaks only about what the catalog does not explain.
    pub(crate) fn explain(&self, path: PathBuf) -> Result {
        let meta = std::fs::symlink_metadata(&path).map_err(text)?;
        let age = SystemTime::now()
            .duration_since(meta.modified().map_err(text)?)
            .map_or(0, |d| d.as_secs() / 86_400);
        let opinion =
            Model::builtin().assess_path(&path, &self.env.home, &self.policy(), meta.len(), age);
        Ok(json!({
            "verdict": verdict(opinion.verdict),
            "category": opinion.category,
            "confidence": opinion.confidence,
            "reasons": opinion.reasons,
            "level": self.policy().level(&path),
            "protected": self.policy().protection(&path),
            "modified": date(modified(&path)),
        }))
    }
}
