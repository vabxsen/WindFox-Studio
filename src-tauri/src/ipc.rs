//! JSON-lines protocol between the UI process and the elevated worker, plus
//! the UI-side client that starts the worker on first use and keeps it alive.

use crate::elevation;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, ReadHalf, WriteHalf};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use tokio::sync::Mutex;
use windows::core::HSTRING;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, OpenEventW, ResetEvent, SetEvent, WaitForSingleObject, SYNCHRONIZATION_SYNCHRONIZE,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Request {
    InstallApp { app_id: String },
    CreateRestorePoint,
    ScanDrivers,
    InstallDrivers { update_ids: Vec<String> },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Reply {
    Progress { payload: Value },
    Done { payload: Value },
    Error { message: String },
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RequestEnvelope {
    pub id: u64,
    pub request: Request,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ReplyEnvelope {
    pub id: u64,
    pub reply: Reply,
}

struct Connection {
    reader: BufReader<ReadHalf<NamedPipeServer>>,
    writer: WriteHalf<NamedPipeServer>,
    cancel: Option<Arc<CancelEvent>>,
}

/// Name of the event that asks the worker to stop a download, derived from
/// its pipe so the worker's command line stays the same.
pub fn cancel_event_name(pipe: &str) -> Option<String> {
    pipe.strip_prefix(r"\\.\pipe\").map(|name| format!(r"Local\{name}-cancel"))
}

/// A manual-reset event: set means "stop the current download". The UI
/// process creates it (so it can set it); the elevated worker only waits on it.
pub struct CancelEvent(HANDLE);

// The handle is only used with thread-safe kernel calls.
unsafe impl Send for CancelEvent {}
unsafe impl Sync for CancelEvent {}

impl CancelEvent {
    fn create(name: &str) -> windows::core::Result<Self> {
        unsafe { CreateEventW(None, true, false, &HSTRING::from(name)) }.map(Self)
    }

    pub fn open(name: &str) -> windows::core::Result<Self> {
        unsafe { OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, &HSTRING::from(name)) }.map(Self)
    }

    fn set(&self) {
        let _ = unsafe { SetEvent(self.0) };
    }

    fn reset(&self) {
        let _ = unsafe { ResetEvent(self.0) };
    }

    pub fn is_set(&self) -> bool {
        let state = unsafe { WaitForSingleObject(self.0, 0) };
        state == WAIT_OBJECT_0
    }
}

impl Drop for CancelEvent {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Owns the connection to the elevated worker. One request runs at a time.
pub struct WorkerClient {
    connection: Mutex<Option<Connection>>,
    next_id: AtomicU64,
    owner_hwnd: std::sync::atomic::AtomicIsize,
}

impl Default for WorkerClient {
    fn default() -> Self {
        Self {
            connection: Mutex::new(None),
            next_id: AtomicU64::new(1),
            owner_hwnd: std::sync::atomic::AtomicIsize::new(0),
        }
    }
}

impl WorkerClient {
    pub fn set_owner_window(&self, hwnd: isize) {
        self.owner_hwnd.store(hwnd, Ordering::Relaxed);
    }

    /// Sends one request and waits for its result. Progress replies are passed
    /// to `on_progress`. Starts the worker (one UAC prompt) if needed.
    pub async fn call(&self, request: Request, on_progress: impl FnMut(Value) + Send) -> Result<Value, String> {
        self.call_with_cancel(request, on_progress, None).await
    }

    /// Like `call`, but setting `cancel` signals the worker to stop.
    pub async fn call_with_cancel(
        &self,
        request: Request,
        mut on_progress: impl FnMut(Value) + Send,
        cancel: Option<Arc<AtomicBool>>,
    ) -> Result<Value, String> {
        let mut guard = self.connection.lock().await;
        if guard.is_none() {
            *guard = Some(self.start().await?);
        }
        let connection = guard.as_mut().expect("connection was just set");

        // Forward the cancel flag to the worker's event while this request runs.
        let watcher = match (cancel, connection.cancel.clone()) {
            (Some(flag), Some(event)) => {
                event.reset();
                Some(tokio::spawn(async move {
                    while !flag.load(Ordering::SeqCst) {
                        tokio::time::sleep(Duration::from_millis(150)).await;
                    }
                    event.set();
                }))
            }
            _ => None,
        };
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let result = exchange(connection, id, request, &mut on_progress).await;
        if let Some(watcher) = watcher {
            watcher.abort();
        }
        result.map_err(|(message, broken)| {
            if broken {
                *guard = None;
            }
            message
        })
    }

    async fn start(&self) -> Result<Connection, String> {
        let pipe_name = format!(r"\\.\pipe\windfox-{}-{:x}", std::process::id(), random_suffix());
        let server = ServerOptions::new()
            .first_pipe_instance(true)
            .reject_remote_clients(true)
            .create(&pipe_name)
            .map_err(|e| format!("Couldn't open a channel to the helper: {e}"))?;

        let cancel = cancel_event_name(&pipe_name).and_then(|name| {
            CancelEvent::create(&name)
                .inspect_err(|e| log::warn!("couldn't create the cancel event: {e}"))
                .ok()
                .map(Arc::new)
        });

        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let owner = self.owner_hwnd.load(Ordering::Relaxed);
        let name = pipe_name.clone();
        log::info!("starting elevated helper: {exe:?} on {pipe_name}");
        tokio::task::spawn_blocking(move || elevation::launch_worker(&exe, &name, owner))
            .await
            .map_err(|e| e.to_string())?
            .inspect_err(|e| log::warn!("helper launch failed: {e}"))?;

        tokio::time::timeout(Duration::from_secs(30), server.connect())
            .await
            .map_err(|_| "The helper didn't respond in time.".to_string())
            .and_then(|r| r.map_err(|e| format!("The helper couldn't connect: {e}")))
            .inspect_err(|e| log::warn!("{e}"))?;

        log::info!("elevated helper connected on {pipe_name}");
        let (read, write) = tokio::io::split(server);
        Ok(Connection { reader: BufReader::new(read), writer: write, cancel })
    }
}

/// Sends one request and reads replies until its result. On error, the bool
/// says whether the connection is broken and must be dropped.
async fn exchange(
    connection: &mut Connection,
    id: u64,
    request: Request,
    on_progress: &mut (impl FnMut(Value) + Send),
) -> Result<Value, (String, bool)> {
    let mut line = serde_json::to_string(&RequestEnvelope { id, request }).map_err(|e| (e.to_string(), false))?;
    line.push('\n');
    if let Err(e) = connection.writer.write_all(line.as_bytes()).await {
        return Err((format!("Lost contact with the helper: {e}"), true));
    }

    loop {
        let mut buf = String::new();
        match connection.reader.read_line(&mut buf).await {
            Ok(0) | Err(_) => return Err(("The helper stopped unexpectedly.".into(), true)),
            Ok(_) => {}
        }
        let Ok(envelope) = serde_json::from_str::<ReplyEnvelope>(buf.trim_end()) else {
            log::warn!("ignoring malformed reply from helper: {}", buf.trim_end());
            continue;
        };
        if envelope.id != id {
            continue;
        }
        match envelope.reply {
            Reply::Progress { payload } => on_progress(payload),
            Reply::Done { payload } => return Ok(payload),
            Reply::Error { message } => return Err((message, false)),
        }
    }
}

/// Unpredictable enough to stop another process from guessing the pipe name.
fn random_suffix() -> u64 {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default(),
    );
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_round_trips_as_json() {
        let envelope = RequestEnvelope {
            id: 7,
            request: Request::InstallApp { app_id: "Valve.Steam".into() },
        };
        let json = serde_json::to_string(&envelope).unwrap();
        assert_eq!(json, r#"{"id":7,"request":{"op":"installApp","appId":"Valve.Steam"}}"#);
        let back: RequestEnvelope = serde_json::from_str(&json).unwrap();
        assert_eq!(back.request, envelope.request);
    }

    #[test]
    fn cancel_event_name_follows_the_pipe() {
        assert_eq!(
            cancel_event_name(r"\\.\pipe\windfox-12-ab").as_deref(),
            Some(r"Local\windfox-12-ab-cancel")
        );
        assert_eq!(cancel_event_name("windfox-12-ab"), None);
    }

    #[test]
    fn cancel_event_can_be_set_and_reset() {
        let name = format!(r"Local\windfox-test-{}-{:x}-cancel", std::process::id(), random_suffix());
        let event = CancelEvent::create(&name).unwrap();
        let seen_by_worker = CancelEvent::open(&name).unwrap();
        assert!(!seen_by_worker.is_set());
        event.set();
        assert!(seen_by_worker.is_set());
        event.reset();
        assert!(!seen_by_worker.is_set());
    }

    #[test]
    fn reply_round_trips_as_json() {
        let json = r#"{"id":1,"reply":{"kind":"error","message":"nope"}}"#;
        let envelope: ReplyEnvelope = serde_json::from_str(json).unwrap();
        assert_eq!(envelope.reply, Reply::Error { message: "nope".into() });
    }
}
