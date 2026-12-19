use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use notify::{Event, EventKind, RecursiveMode, Watcher as _};

use crate::organize::{plan_files, resolved};
use crate::{
    Cancel, Catalog, Conflicts, Error, FileInfo, Journal, Policy, Result, Rule, Settings, Watch,
    apply, mount_points,
};

#[derive(Clone, Debug, Default)]
pub struct WatchStatus {
    pub running: bool,
    pub processed: u64,
    pub last_error: Option<String>,
}

/// Organizes new files. It only moves or copies, under names that are free.
pub struct WatchService {
    stop: Cancel,
    status: Arc<Mutex<WatchStatus>>,
    thread: Option<JoinHandle<()>>,
}

struct Worker {
    watches: Vec<Watch>,
    settings: Settings,
    rules: Vec<Rule>,
    policy: Policy,
    catalog: Catalog,
    journal: Journal,
    /// A file is handled once its size stays still this long.
    settle: Duration,
}

impl WatchService {
    pub fn start(
        settings: &Settings,
        rules: Vec<Rule>,
        policy: Policy,
        data: &Path,
        settle: Duration,
    ) -> Result<Self> {
        let (send, receive) = channel();
        let mut watcher = notify::recommended_watcher(send).map_err(|e| watch_error(data, e))?;
        let watches: Vec<Watch> = settings
            .watches
            .iter()
            .map(|w| Watch {
                folder: resolved(&w.folder),
                destination: resolved(&w.destination),
                recursive: w.recursive,
            })
            .collect();
        for watch in &watches {
            let mode = match watch.recursive {
                true => RecursiveMode::Recursive,
                false => RecursiveMode::NonRecursive,
            };
            watcher
                .watch(&watch.folder, mode)
                .map_err(|e| watch_error(&watch.folder, e))?;
        }
        let mut settings = settings.clone();
        // Nobody is there to confirm a replacement.
        if settings.conflicts == Conflicts::Overwrite {
            settings.conflicts = Conflicts::Rename;
        }
        let worker = Worker {
            watches,
            settings,
            rules,
            policy,
            catalog: Catalog::builtin(),
            journal: Journal::open(data)?,
            settle,
        };
        let stop = Cancel::default();
        let status = Arc::new(Mutex::new(WatchStatus {
            running: true,
            ..Default::default()
        }));
        let thread = {
            let (stop, status) = (stop.clone(), status.clone());
            std::thread::spawn(move || {
                // The watcher lives as long as the loop that reads from it.
                let _watcher = watcher;
                worker.run(receive, &stop, &status);
            })
        };
        Ok(Self {
            stop,
            status,
            thread: Some(thread),
        })
    }

    pub fn status(&self) -> WatchStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Returns once nothing is running anymore.
    pub fn stop(&mut self) {
        self.stop.cancel();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        if let Ok(mut status) = self.status.lock() {
            status.running = false;
        }
    }
}

impl Drop for WatchService {
    fn drop(&mut self) {
        self.stop();
    }
}

fn watch_error(path: &Path, e: notify::Error) -> Error {
    Error::Io(path.into(), std::io::Error::other(e))
}

impl Worker {
    fn run(
        &self,
        events: Receiver<notify::Result<Event>>,
        stop: &Cancel,
        status: &Mutex<WatchStatus>,
    ) {
        let mut waiting: HashMap<PathBuf, (u64, Instant)> = HashMap::new();
        let tick = (self.settle / 4).max(Duration::from_millis(20));
        while !stop.is_cancelled() {
            match events.recv_timeout(tick) {
                Ok(Ok(event))
                    if !matches!(event.kind, EventKind::Access(_) | EventKind::Remove(_)) =>
                {
                    for path in event.paths {
                        waiting.entry(path).or_insert((u64::MAX, Instant::now()));
                    }
                }
                Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            let mut ready = Vec::new();
            waiting.retain(|path, (size, since)| {
                let Ok(meta) = std::fs::symlink_metadata(path) else {
                    return false;
                };
                if !meta.is_file() {
                    return false;
                }
                if meta.len() != *size {
                    (*size, *since) = (meta.len(), Instant::now());
                }
                let settled = since.elapsed() >= self.settle;
                if settled {
                    ready.push(path.clone());
                }
                !settled
            });
            for path in ready {
                let result = self.handle(&path);
                let Ok(mut status) = status.lock() else {
                    return;
                };
                match result {
                    Ok(done) => status.processed += done,
                    Err(e) => status.last_error = Some(e.to_string()),
                }
            }
        }
    }

    fn handle(&self, path: &Path) -> Result<u64> {
        let watch = self
            .watches
            .iter()
            .find(|w| path.starts_with(&w.folder) && !path.starts_with(&w.destination));
        let Some(watch) = watch else { return Ok(0) };
        if self.settings.exclusions.matches(&watch.folder, path) {
            return Ok(0);
        }
        let meta = std::fs::metadata(path).map_err(|e| Error::Io(path.into(), e))?;
        let file = FileInfo::new(path, &meta, &self.catalog, &self.settings);
        let preview = plan_files(
            vec![file],
            &watch.destination,
            false,
            &self.settings,
            &self.rules,
            &self.policy,
            Vec::new(),
        )?;
        if preview.plan.is_empty() {
            return Ok(0);
        }
        // Turning the watcher on is the confirmation for these moves and copies.
        let report = apply(
            &preview.plan,
            preview.plan.hash(),
            &self.policy,
            &mount_points(),
            &self.journal,
        )?;
        Ok(report.outcomes.len() as u64)
    }
}
