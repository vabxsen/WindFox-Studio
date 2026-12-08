//! Runs a batch of app installs one after another and reports progress to
//! the UI through `install-progress` and `install-finished` events.

use crate::catalog::{catalog, CatalogApp};
use crate::elevation::DECLINED_MESSAGE;
use crate::ipc::{Request, WorkerClient};
use crate::winget::{self, CancelCheck, InstallOutcome, InstallState, LiveStatus, Stage};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallProgress {
    pub id: String,
    pub state: InstallState,
    pub message: String,
    /// Where a running install is; the UI only offers Cancel before `installing`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<Stage>,
    /// Download progress from 0.0 to 1.0, when winget reports a size.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fraction: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub downloaded_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes_per_second: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallSummary {
    pub installed: usize,
    pub already_installed: usize,
    pub failed: usize,
    pub cancelled: usize,
    pub reboot_required: bool,
    pub simulated: bool,
}

impl InstallSummary {
    fn add(&mut self, state: InstallState) {
        match state {
            InstallState::Installed => self.installed += 1,
            InstallState::AlreadyInstalled => self.already_installed += 1,
            InstallState::RebootRequired => {
                self.installed += 1;
                self.reboot_required = true;
            }
            InstallState::Failed => self.failed += 1,
            InstallState::Cancelled => self.cancelled += 1,
            InstallState::Queued | InstallState::Installing => {}
        }
    }
}

fn send(app: &AppHandle, progress: InstallProgress) {
    let _ = app.emit("install-progress", progress);
}

fn emit(app: &AppHandle, id: &str, state: InstallState, message: impl Into<String>) {
    send(
        app,
        InstallProgress {
            id: id.to_string(),
            state,
            message: message.into(),
            stage: None,
            fraction: None,
            downloaded_bytes: None,
            total_bytes: None,
            bytes_per_second: None,
        },
    );
}

/// Forwards one live status update as an `Installing` progress event.
fn emit_live(app: &AppHandle, id: &str, status: LiveStatus) {
    send(
        app,
        InstallProgress {
            id: id.to_string(),
            state: InstallState::Installing,
            message: status.message,
            stage: Some(status.stage),
            fraction: status.fraction,
            downloaded_bytes: status.downloaded_bytes,
            total_bytes: status.total_bytes,
            bytes_per_second: status.bytes_per_second,
        },
    );
}

/// Cancel flags for the apps in the running batch, keyed by lower-case ID.
#[derive(Default)]
pub struct Cancels {
    flags: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl Cancels {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<AtomicBool>>> {
        self.flags.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Fresh flags for a new batch, one per app, in order.
    fn begin(&self, apps: &[CatalogApp]) -> Vec<Arc<AtomicBool>> {
        let mut flags = self.lock();
        flags.clear();
        apps.iter().map(|a| flags.entry(a.id.to_ascii_lowercase()).or_default().clone()).collect()
    }

    fn finish(&self) {
        self.lock().clear();
    }

    /// Cancels one app, or every app in the batch when `id` is None.
    /// Returns how many apps were flagged.
    pub fn cancel(&self, id: Option<&str>) -> usize {
        let flags = self.lock();
        let targets: Vec<&Arc<AtomicBool>> = match id {
            Some(id) => flags.get(&id.to_ascii_lowercase()).into_iter().collect(),
            None => flags.values().collect(),
        };
        for flag in &targets {
            flag.store(true, Ordering::SeqCst);
        }
        targets.len()
    }
}

/// Catalog apps for the requested IDs, in order, without duplicates.
pub fn resolve(ids: &[String]) -> (Vec<CatalogApp>, Vec<String>) {
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    let mut unknown = Vec::new();
    for id in ids {
        if !seen.insert(id.to_ascii_lowercase()) {
            continue;
        }
        match catalog().find(id) {
            Some(app) => apps.push(app.clone()),
            None => unknown.push(id.clone()),
        }
    }
    (apps, unknown)
}

pub async fn run_batch(
    app: AppHandle,
    worker: Arc<WorkerClient>,
    cancels: Arc<Cancels>,
    ids: Vec<String>,
    simulate: bool,
) -> InstallSummary {
    let (apps, unknown) = resolve(&ids);
    let flags = cancels.begin(&apps);
    let mut summary = InstallSummary { simulated: simulate, ..Default::default() };

    for id in &unknown {
        emit(&app, id, InstallState::Failed, "This app isn't in the catalog");
        summary.failed += 1;
    }
    for entry in &apps {
        emit(&app, &entry.id, InstallState::Queued, "Waiting");
    }

    // After a declined UAC prompt, don't ask again for every app in the batch.
    let mut declined = false;

    for (entry, flag) in apps.into_iter().zip(flags) {
        if flag.load(Ordering::SeqCst) {
            log::info!("{}: cancelled before it started", entry.id);
            summary.add(InstallState::Cancelled);
            emit(&app, &entry.id, InstallState::Cancelled, "Cancelled");
            continue;
        }
        emit_live(&app, &entry.id, LiveStatus::new(Stage::Starting, "Starting…", None));
        let outcome = if simulate || !entry.elevated {
            let job = entry.clone();
            let handle = app.clone();
            let cancel: CancelCheck = {
                let flag = flag.clone();
                Arc::new(move || flag.load(Ordering::SeqCst))
            };
            tauri::async_runtime::spawn_blocking(move || {
                winget::run_install(&job, simulate, cancel, |status| emit_live(&handle, &job.id, status))
            })
            .await
            .unwrap_or_else(|e| InstallOutcome::failed(e.to_string()))
        } else if declined {
            InstallOutcome::failed(DECLINED_MESSAGE)
        } else {
            let handle = app.clone();
            let id = entry.id.clone();
            let on_progress = move |value: serde_json::Value| {
                if let Ok(status) = serde_json::from_value::<LiveStatus>(value) {
                    emit_live(&handle, &id, status);
                }
            };
            let request = Request::InstallApp { app_id: entry.id.clone() };
            match worker.call_with_cancel(request, on_progress, Some(flag.clone())).await {
                Ok(value) => serde_json::from_value(value)
                    .unwrap_or_else(|e| InstallOutcome::failed(format!("Unexpected reply: {e}"))),
                Err(message) => {
                    declined = message == DECLINED_MESSAGE;
                    InstallOutcome::failed(message)
                }
            }
        };
        log::info!("{}: {:?} ({})", entry.id, outcome.state, outcome.message);
        summary.add(outcome.state);
        emit(&app, &entry.id, outcome.state, outcome.message);
    }

    cancels.finish();
    let _ = app.emit("install-finished", &summary);
    summary
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_dedupes_and_flags_unknown_ids() {
        let ids = vec!["Valve.Steam".into(), "valve.steam".into(), "Evil.App".into()];
        let (apps, unknown) = resolve(&ids);
        assert_eq!(apps.len(), 1);
        assert_eq!(unknown, vec!["Evil.App".to_string()]);
    }

    #[test]
    fn summary_counts_states() {
        let mut s = InstallSummary::default();
        s.add(InstallState::Installed);
        s.add(InstallState::RebootRequired);
        s.add(InstallState::AlreadyInstalled);
        s.add(InstallState::Failed);
        s.add(InstallState::Cancelled);
        assert_eq!((s.installed, s.already_installed, s.failed, s.reboot_required), (2, 1, 1, true));
        assert_eq!(s.cancelled, 1);
    }

    #[test]
    fn cancels_flag_one_app_or_all() {
        let (apps, _) = resolve(&["Valve.Steam".into(), "7zip.7zip".into()]);
        let cancels = Cancels::default();
        let flags = cancels.begin(&apps);
        assert_eq!(cancels.cancel(Some("VALVE.STEAM")), 1);
        assert!(flags[0].load(Ordering::SeqCst) && !flags[1].load(Ordering::SeqCst));
        assert_eq!(cancels.cancel(Some("Not.There")), 0);
        assert_eq!(cancels.cancel(None), 2);
        assert!(flags[1].load(Ordering::SeqCst));
        cancels.finish();
        assert_eq!(cancels.cancel(None), 0);
    }
}
