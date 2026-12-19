//! Optional external AI. Off by default; only minimal, anonymised metadata is ever sent.

use std::path::Path;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use reforged_core::{Cancel, Level};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::model::Verdict;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Provider {
    #[default]
    Anthropic,
    /// Any server that speaks the OpenAI chat API, including local ones.
    OpenAi,
}

/// Saved settings. The API key is not one of them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    pub enabled: bool,
    pub provider: Provider,
    pub url: String,
    pub model: String,
    pub additions: String,
    pub skills: Vec<String>,
    pub max_items: usize,
    pub max_tokens: u32,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: Provider::Anthropic,
            url: "https://api.anthropic.com".into(),
            model: "claude-opus-5-5".into(),
            additions: String::new(),
            skills: Vec::new(),
            max_items: 100,
            max_tokens: 16_000,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum AiError {
    #[error("the external AI is turned off")]
    Disabled,
    #[error("the address must use https, or http on this computer")]
    Insecure,
    #[error("cancelled")]
    Cancelled,
    #[error("the request failed: {0}")]
    Network(String),
    #[error("the answer was discarded: {0}")]
    Invalid(&'static str),
    #[error("the system keychain failed: {0}")]
    Keychain(String),
}

/// Where the key lives.
pub trait KeyStore {
    fn get(&self, account: &str) -> Result<Option<String>, AiError>;
    fn set(&self, account: &str, key: &str) -> Result<(), AiError>;
    fn delete(&self, account: &str) -> Result<(), AiError>;
}

impl AiSettings {
    /// One key per server, so a key is never sent to a server it was not typed for.
    pub fn key_account(&self) -> String {
        let origin = reqwest::Url::parse(&self.url)
            .map(|u| u.origin().ascii_serialization())
            .unwrap_or_default();
        format!("ai-api-key {:?} {origin}", self.provider)
    }
}

pub struct Keychain;

impl Keychain {
    fn entry(account: &str) -> Result<keyring::Entry, AiError> {
        keyring::Entry::new("fileforge-reforged", account)
            .map_err(|e| AiError::Keychain(e.to_string()))
    }
}

impl KeyStore for Keychain {
    fn get(&self, account: &str) -> Result<Option<String>, AiError> {
        match Self::entry(account)?.get_password() {
            Ok(key) => Ok(Some(key)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(AiError::Keychain(e.to_string())),
        }
    }

    fn set(&self, account: &str, key: &str) -> Result<(), AiError> {
        Self::entry(account)?
            .set_password(key)
            .map_err(|e| AiError::Keychain(e.to_string()))
    }

    fn delete(&self, account: &str) -> Result<(), AiError> {
        match Self::entry(account)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(AiError::Keychain(e.to_string())),
        }
    }
}

/// What the person may see about one item.
#[derive(Clone, Debug)]
pub struct Item {
    pub path: std::path::PathBuf,
    pub is_dir: bool,
    pub size: u64,
    /// `YYYY-MM-DD`.
    pub modified: String,
}

const PERSONAL: [&str; 7] = [
    "desktop",
    "documents",
    "downloads",
    "music",
    "pictures",
    "videos",
    "movies",
];

/// Removes who the person is and what their own files are called.
pub fn anonymize(path: &Path, home: &Path, names: &[String]) -> String {
    let (prefix, rest) = match path.strip_prefix(home) {
        Ok(rest) => ("~/", rest),
        Err(_) => ("", path),
    };
    let parts: Vec<String> = rest
        .to_string_lossy()
        .replace('\\', "/")
        .split('/')
        .map(str::to_string)
        .collect();
    let personal = !prefix.is_empty()
        && parts
            .first()
            .is_some_and(|p| PERSONAL.contains(&p.to_lowercase().as_str()));
    // Folders that hold other people's or this person's account name.
    let mut after_users = false;
    let last = parts.len().saturating_sub(1);
    let hidden: Vec<String> = parts
        .iter()
        .enumerate()
        .map(|(i, part)| {
            let account = after_users
                || names
                    .iter()
                    .any(|n| !n.is_empty() && n.eq_ignore_ascii_case(part));
            after_users =
                prefix.is_empty() && ["home", "users"].contains(&part.to_lowercase().as_str());
            if account {
                "user".into()
            } else if personal && i > 0 {
                let extension = part
                    .rsplit_once('.')
                    .filter(|(n, e)| !n.is_empty() && e.len() <= 8);
                match (i == last, extension) {
                    (true, Some((_, e))) => format!("file.{e}"),
                    (true, None) => "item".into(),
                    (false, _) => "folder".into(),
                }
            } else if part.contains('@') {
                "account".into()
            } else {
                let mut part = part.clone();
                for name in names.iter().filter(|n| n.len() > 2) {
                    part = part.replace(name.as_str(), "user");
                }
                part
            }
        })
        .collect();
    format!("{prefix}{}", hidden.join("/"))
}

#[derive(Clone, Debug)]
pub struct Prepared {
    pub url: String,
    pub body: Value,
    provider: Provider,
    count: usize,
}

impl Prepared {
    /// Exactly what leaves the computer, apart from the key.
    pub fn preview(&self) -> String {
        format!(
            "POST {}\n{}",
            self.url,
            serde_json::to_string_pretty(&self.body).unwrap_or_default()
        )
    }
}

fn schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["opinions"],
        "properties": {"opinions": {"type": "array", "items": {
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "verdict", "reason"],
            "properties": {
                "id": {"type": "string"},
                "verdict": {"type": "string", "enum": ["clean", "review", "keep"]},
                "reason": {"type": "string"}
            }
        }}}
    })
}

/// Loopback may be plain http (Ollama, LM Studio); anything else must be encrypted.
fn allowed(url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(url) else {
        return false;
    };
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    url.scheme() == "https" || (url.scheme() == "http" && local)
}

pub fn prepare(
    settings: &AiSettings,
    system: &str,
    language: &str,
    items: &[Item],
    home: &Path,
    names: &[String],
) -> Result<Prepared, AiError> {
    if !settings.enabled {
        return Err(AiError::Disabled);
    }
    let items: Vec<Value> = items
        .iter()
        .take(settings.max_items)
        .enumerate()
        .map(|(i, item)| {
            json!({
                "id": format!("i{i}"),
                "path": anonymize(&item.path, home, names),
                "kind": if item.is_dir { "folder" } else { "file" },
                "bytes": item.size,
                "modified": item.modified,
            })
        })
        .collect();
    let count = items.len();
    let user = json!({ "language": language, "items": items }).to_string();
    let base = settings.url.trim_end_matches('/');
    let (url, body) = match settings.provider {
        Provider::Anthropic => {
            let mut body = json!({
                "model": settings.model,
                "max_tokens": settings.max_tokens,
                "system": system,
                "messages": [{"role": "user", "content": user}],
                "output_config": {"format": {"type": "json_schema", "schema": schema()}},
            });
            // A declined request is retried on another model within the same call.
            if settings.model == "claude-opus-5-5" {
                body["fallbacks"] = json!("default");
                // Sorting a short list needs little thinking.
                body["output_config"]["effort"] = json!("low");
            }
            (format!("{base}/v1/messages"), body)
        }
        Provider::OpenAi => {
            let body = json!({
                "model": settings.model,
                "max_tokens": settings.max_tokens,
                "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}],
                "response_format": {"type": "json_schema", "json_schema": {"name": "opinions", "strict": true, "schema": schema()}},
            });
            (format!("{base}/chat/completions"), body)
        }
    };
    if !allowed(&url) {
        return Err(AiError::Insecure);
    }
    Ok(Prepared {
        url,
        body,
        provider: settings.provider,
        count,
    })
}

#[derive(Clone, Debug)]
pub struct External {
    /// Index into the items sent.
    pub item: usize,
    pub verdict: Verdict,
    pub reason: String,
}

#[derive(Debug)]
pub struct Answer {
    pub opinions: Vec<External>,
    /// Input and output tokens, when the provider says.
    pub usage: Option<(u64, u64)>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Opinions {
    opinions: Vec<Raw>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    id: String,
    verdict: String,
    reason: String,
}

/// Anything unexpected discards the whole answer.
pub fn parse(prepared: &Prepared, response: &Value) -> Result<Answer, AiError> {
    let (text, usage) = match prepared.provider {
        Provider::Anthropic => {
            if response["stop_reason"] != "end_turn" {
                return Err(AiError::Invalid("the model did not finish"));
            }
            let blocks = response["content"]
                .as_array()
                .ok_or(AiError::Invalid("no content"))?;
            let text = blocks
                .iter()
                .rev()
                .find(|b| b["type"] == "text")
                .and_then(|b| b["text"].as_str());
            (text, ("input_tokens", "output_tokens"))
        }
        Provider::OpenAi => (
            response["choices"][0]["message"]["content"].as_str(),
            ("prompt_tokens", "completion_tokens"),
        ),
    };
    let text = text.ok_or(AiError::Invalid("no text"))?;
    let parsed: Opinions =
        serde_json::from_str(text).map_err(|_| AiError::Invalid("unexpected format"))?;
    let mut opinions = Vec::new();
    for raw in parsed.opinions {
        let item = raw
            .id
            .strip_prefix('i')
            .and_then(|n| n.parse::<usize>().ok())
            .filter(|n| *n < prepared.count && raw.id == format!("i{n}"))
            .ok_or(AiError::Invalid("unknown id"))?;
        let verdict = match raw.verdict.as_str() {
            "clean" => Verdict::Cleanable,
            "review" => Verdict::Review,
            "keep" => Verdict::Keep,
            _ => return Err(AiError::Invalid("unknown verdict")),
        };
        opinions.push(External {
            item,
            verdict,
            reason: raw.reason.chars().take(300).collect(),
        });
    }
    let tokens = &response["usage"];
    let usage = tokens[usage.0].as_u64().zip(tokens[usage.1].as_u64());
    Ok(Answer { opinions, usage })
}

fn post(prepared: &Prepared, key: Option<&str>) -> Result<Value, String> {
    let client = reqwest::blocking::Client::builder()
        // A redirect must never carry the key somewhere else.
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    let mut request = client.post(&prepared.url).json(&prepared.body);
    match prepared.provider {
        Provider::Anthropic => {
            request = request.header("anthropic-version", "2026-10-21");
            if prepared.body.get("fallbacks").is_some() {
                request = request.header("anthropic-beta", "server-side-fallback-2026-07-01");
            }
            if let Some(key) = key {
                request = request.header("x-api-key", key);
            }
        }
        Provider::OpenAi => {
            if let Some(key) = key {
                request = request.bearer_auth(key);
            }
        }
    }
    let response = request.send().map_err(|e| e.to_string())?;
    let status = response.status();
    if !status.is_success() {
        // The body may echo what was sent, so only the status is reported.
        return Err(format!("status {}", status.as_u16()));
    }
    response.json().map_err(|_| "not JSON".to_string())
}

/// Sends what was previewed. Cancelling abandons the request at once.
pub fn send(prepared: &Prepared, key: Option<String>, cancel: &Cancel) -> Result<Answer, AiError> {
    let (done, wait) = channel();
    let request = prepared.clone();
    std::thread::spawn(move || {
        let _ = done.send(post(&request, key.as_deref()));
    });
    loop {
        if cancel.is_cancelled() {
            return Err(AiError::Cancelled);
        }
        match wait.recv_timeout(Duration::from_millis(100)) {
            Ok(result) => return parse(prepared, &result.map_err(AiError::Network)?),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err(AiError::Network("interrupted".into()));
            }
        }
    }
}

/// The most cautious of the policy and every opinion. Advice can never lower a level.
pub fn combine(policy: Level, opinions: &[Verdict]) -> Level {
    opinions.iter().fold(policy, |level, verdict| {
        level.max(match verdict {
            Verdict::Cleanable => Level::Safe,
            _ => Level::Review,
        })
    })
}
