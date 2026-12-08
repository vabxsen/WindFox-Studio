//! Thin wrapper around the `winget` command line.

use crate::catalog::CatalogApp;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallState {
    Queued,
    Installing,
    Installed,
    AlreadyInstalled,
    RebootRequired,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallOutcome {
    pub state: InstallState,
    pub message: String,
}

impl InstallOutcome {
    pub fn failed(message: impl Into<String>) -> Self {
        Self { state: InstallState::Failed, message: message.into() }
    }

    pub fn cancelled() -> Self {
        Self { state: InstallState::Cancelled, message: "Cancelled".into() }
    }
}

/// Asked between steps and while downloading; true means stop.
pub type CancelCheck = Arc<dyn Fn() -> bool + Send + Sync>;

/// Arguments for a silent, non-interactive install of one catalog app.
pub fn install_args(app: &CatalogApp) -> Vec<String> {
    [
        "install",
        "--id",
        &app.id,
        "--exact",
        "--source",
        app.source.as_str(),
        "--silent",
        "--accept-package-agreements",
        "--accept-source-agreements",
        "--disable-interactivity",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Maps a winget exit code to a state and a short, friendly message.
/// Codes come from winget's `returnCodes.md`.
pub fn describe_exit_code(code: i32) -> (InstallState, &'static str) {
    use InstallState::*;
    match code as u32 {
        0 => (Installed, "Installed"),
        0x8A15_0061 | 0x8A15_010D => (AlreadyInstalled, "Already installed"),
        0x8A15_010E => (AlreadyInstalled, "A newer version is already installed"),
        0x8A15_0109 | 0x8A15_010B => (RebootRequired, "Installed. Restart your PC to finish."),
        0x8A15_010A => (Failed, "Restart your PC, then try again"),
        0x8A15_0014 | 0x8A15_0017 => (Failed, "Package not found"),
        0x8A15_0016 => (Failed, "More than one package matched"),
        0x8A15_0010 => (Failed, "No installer is available for this PC"),
        0x8A15_0011 => (Failed, "The installer didn't match its expected hash, so it was blocked"),
        0x8A15_0008 | 0x8A15_0086 => (Failed, "Download failed"),
        0x8A15_003A | 0x8A15_010F | 0x8A15_001B | 0x8A15_001C => (Failed, "Blocked by a policy on this PC"),
        0x8A15_010C | 0x8A15_0005 => (Failed, "Cancelled"),
        0x8A15_0101 | 0x8A15_0103 | 0x8A15_0111 => (Failed, "The app is running. Close it and retry."),
        0x8A15_0102 => (Failed, "Another installation is running. Retry in a moment."),
        0x8A15_0105 => (Failed, "Not enough disk space"),
        0x8A15_0107 => (Failed, "No internet connection"),
        0x8A15_0104 | 0x8A15_0110 | 0x8A15_004C => (Failed, "A required dependency couldn't be installed"),
        0x8A15_001E | 0x8A15_007F..=0x8A15_0085 => (Failed, "Microsoft Store install failed"),
        0x8A15_0041 | 0x8A15_0046 => (Failed, "The package agreements weren't accepted"),
        _ => (Failed, "The installer failed"),
    }
}

/// Turns a finished winget run into an outcome.
pub fn outcome_from(code: i32, stdout: &str) -> InstallOutcome {
    let (mut state, message) = describe_exit_code(code);
    let mut message = message.to_string();
    if state == InstallState::Failed {
        let lower = stdout.to_ascii_lowercase();
        if lower.contains("already installed") || lower.contains("no newer package versions") {
            state = InstallState::AlreadyInstalled;
            message = "Already installed".into();
        } else {
            message = format!("{message} (0x{:08X})", code as u32);
        }
    }
    InstallOutcome { state, message }
}

/// Where one install is. Cancelling is only offered before `Installing`:
/// stopping an installer halfway could leave a broken app behind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    #[default]
    Starting,
    Downloading,
    Installing,
}

/// Live status of one install while winget runs, shown under the app's name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveStatus {
    #[serde(default)]
    pub stage: Stage,
    pub message: String,
    /// 0.0 to 1.0 while the download size is known; None when it isn't.
    pub fraction: Option<f32>,
    /// Bytes downloaded so far and the installer's size, when winget shows them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downloaded_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_bytes: Option<u64>,
    /// Smoothed download speed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes_per_second: Option<u64>,
}

impl LiveStatus {
    pub fn new(stage: Stage, message: impl Into<String>, fraction: Option<f32>) -> Self {
        Self {
            stage,
            message: message.into(),
            fraction,
            downloaded_bytes: None,
            total_bytes: None,
            bytes_per_second: None,
        }
    }

    fn download(done: f64, total: f64, speed: Option<f64>) -> Self {
        let mut message = format!("Downloading {} of {}", format_size(done), format_size(total));
        if let Some(speed) = speed {
            message.push_str(&format!(" · {}/s", format_size(speed)));
        }
        Self {
            stage: Stage::Downloading,
            message,
            fraction: (total > 0.0).then(|| (done / total).clamp(0.0, 1.0) as f32),
            downloaded_bytes: Some(done as u64),
            total_bytes: Some(total as u64),
            bytes_per_second: speed.map(|s| s as u64),
        }
    }
}

/// Turns winget's console output into [`LiveStatus`] updates. winget redraws
/// its progress bar with carriage returns, e.g.
/// `  ██████████▒▒▒▒▒▒  1.20 GB / 1.90 GB` or `  ███▒▒▒  45%`.
pub struct ProgressTracker {
    phase: Stage,
    last_emit: Option<Instant>,
    last_sample: Option<(Instant, f64)>,
    speed: Option<f64>,
}

impl Default for ProgressTracker {
    fn default() -> Self {
        Self { phase: Stage::Starting, last_emit: None, last_sample: None, speed: None }
    }
}

impl ProgressTracker {
    /// How often a progress-bar redraw may update the UI.
    const THROTTLE: Duration = Duration::from_millis(400);

    pub fn stage(&self) -> Stage {
        self.phase
    }

    /// Feeds one line of output; returns a status when the UI should update.
    pub fn feed(&mut self, raw: &str, now: Instant) -> Option<LiveStatus> {
        let line = strip_vt(raw);
        let line = line.trim();
        if line.is_empty() {
            return None;
        }

        if let Some((done, total)) = parse_bytes(line) {
            self.phase = Stage::Downloading;
            self.update_speed(done, now);
            if !self.due(now) && done < total {
                return None;
            }
            let speed = self.speed.filter(|s| *s > 0.0 && done < total);
            return self.emit(now, LiveStatus::download(done, total, speed));
        }

        if let Some(percent) = parse_percent(line) {
            if self.phase == Stage::Installing || (!self.due(now) && percent < 100.0) {
                return None;
            }
            self.phase = Stage::Downloading;
            let status = LiveStatus::new(Stage::Downloading, format!("Downloading… {percent:.0}%"), Some(percent / 100.0));
            return self.emit(now, status);
        }

        let lower = line.to_ascii_lowercase();
        if lower.starts_with("downloading") && self.phase == Stage::Starting {
            self.phase = Stage::Downloading;
            return self.emit(now, LiveStatus::new(Stage::Downloading, "Downloading…", None));
        }
        if lower.contains("starting package install") && self.phase != Stage::Installing {
            self.phase = Stage::Installing;
            return self.emit(now, LiveStatus::new(Stage::Installing, "Installing…", None));
        }
        None
    }

    fn due(&self, now: Instant) -> bool {
        self.last_emit.is_none_or(|t| now.duration_since(t) >= Self::THROTTLE)
    }

    fn emit(&mut self, now: Instant, status: LiveStatus) -> Option<LiveStatus> {
        self.last_emit = Some(now);
        Some(status)
    }

    /// Smoothed download speed in bytes per second, from samples at least a second apart.
    fn update_speed(&mut self, done: f64, now: Instant) {
        match self.last_sample {
            None => self.last_sample = Some((now, done)),
            Some((t, bytes)) => {
                let secs = now.duration_since(t).as_secs_f64();
                if secs >= 1.0 && done >= bytes {
                    let rate = (done - bytes) / secs;
                    self.speed = Some(match self.speed {
                        Some(previous) => previous * 0.6 + rate * 0.4,
                        None => rate,
                    });
                    self.last_sample = Some((now, done));
                }
            }
        }
    }
}

/// Removes ANSI/VT escape sequences (colors, cursor moves) from a line.
fn strip_vt(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                // Parameters and intermediates, then one final byte in @..~.
                for n in chars.by_ref() {
                    if ('@'..='~').contains(&n) {
                        break;
                    }
                }
            } else {
                chars.next();
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn unit_bytes(unit: &str) -> Option<f64> {
    Some(match unit.to_ascii_uppercase().as_str() {
        "B" | "BYTES" => 1.0,
        "KB" | "KIB" => 1024.0,
        "MB" | "MIB" => 1024.0 * 1024.0,
        "GB" | "GIB" => 1024.0 * 1024.0 * 1024.0,
        "TB" | "TIB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    })
}

/// Parses "1.20 GB / 1.90 GB" anywhere in a line into (done, total) bytes.
fn parse_bytes(line: &str) -> Option<(f64, f64)> {
    let (left, right) = line.split_once(" / ")?;
    let mut left = left.split_whitespace().rev();
    let (done_unit, done) = (left.next()?, left.next()?);
    let mut right = right.split_whitespace();
    let (total, total_unit) = (right.next()?, right.next()?);
    let done = done.parse::<f64>().ok()? * unit_bytes(done_unit)?;
    let total = total.parse::<f64>().ok()? * unit_bytes(total_unit)?;
    (total > 0.0 && done >= 0.0).then_some((done.min(total), total))
}

/// Parses a trailing "45%" in a progress-bar line.
fn parse_percent(line: &str) -> Option<f32> {
    let token = line.split_whitespace().last()?.strip_suffix('%')?;
    let value = token.parse::<f32>().ok()?;
    (0.0..=100.0).contains(&value).then_some(value)
}

/// "1.9 GB", "640 MB", "8.5 MB", "512 KB".
fn format_size(bytes: f64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = MB * 1024.0;
    if bytes >= GB {
        format!("{:.1} GB", bytes / GB)
    } else if bytes >= 10.0 * MB {
        format!("{:.0} MB", bytes / MB)
    } else if bytes >= MB {
        format!("{:.1} MB", bytes / MB)
    } else {
        format!("{:.0} KB", (bytes / 1024.0).max(1.0))
    }
}

/// Installs one app, reporting live download/install status through
/// `on_status`. `cancel` stops it while it's still downloading; once the
/// app's own installer runs it's left to finish. In simulate mode nothing
/// runs; the command is only logged.
pub fn run_install(
    app: &CatalogApp,
    simulate: bool,
    cancel: CancelCheck,
    mut on_status: impl FnMut(LiveStatus),
) -> InstallOutcome {
    let args = install_args(app);
    if simulate {
        log::info!("[simulate] winget {}", args.join(" "));
        const TOTAL: f64 = 24.0 * 1024.0 * 1024.0;
        for step in 0..=8 {
            if cancel() {
                return InstallOutcome::cancelled();
            }
            let done = TOTAL * step as f64 / 8.0;
            let speed = (step < 8).then_some(8.0 * 1024.0 * 1024.0);
            on_status(LiveStatus::download(done, TOTAL, speed));
            std::thread::sleep(Duration::from_millis(250));
        }
        on_status(LiveStatus::new(Stage::Installing, "Installing…", None));
        std::thread::sleep(Duration::from_millis(300));
        return InstallOutcome {
            state: InstallState::Installed,
            message: "Simulated: nothing was installed".into(),
        };
    }

    log::info!("winget {}", args.join(" "));
    let child = Command::new("winget")
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(err) => return InstallOutcome::failed(format!("Couldn't start winget: {err}")),
    };
    let stdout = child.stdout.take();
    let child = Arc::new(Mutex::new(child));

    // Watches for a cancel request and stops winget, but only before the
    // app's own installer has started.
    let installing = Arc::new(AtomicBool::new(false));
    let finished = Arc::new(AtomicBool::new(false));
    let cancelled = Arc::new(AtomicBool::new(false));
    let watcher = {
        let (child, installing, finished, cancelled) =
            (child.clone(), installing.clone(), finished.clone(), cancelled.clone());
        std::thread::spawn(move || {
            while !finished.load(Ordering::SeqCst) {
                if !installing.load(Ordering::SeqCst) && cancel() {
                    if let Ok(mut child) = child.lock() {
                        let _ = child.kill();
                    }
                    cancelled.store(true, Ordering::SeqCst);
                    break;
                }
                std::thread::sleep(Duration::from_millis(150));
            }
        })
    };

    // Read output as it arrives. Progress bars redraw with \r, so split on
    // both \r and \n. Keep the text lines (not the bars) for the outcome.
    let mut tracker = ProgressTracker::default();
    let mut transcript = String::new();
    let mut pending: Vec<u8> = Vec::new();
    let mut buf = [0u8; 4096];
    if let Some(mut stdout) = stdout {
        let mut handle_line = |bytes: &[u8], transcript: &mut String| {
            let line = String::from_utf8_lossy(bytes);
            let status = tracker.feed(&line, Instant::now());
            if tracker.stage() == Stage::Installing {
                installing.store(true, Ordering::SeqCst);
            }
            if let Some(status) = status {
                on_status(status);
            }
            let text = strip_vt(&line);
            let text = text.trim();
            if !text.is_empty() && !text.contains('\u{2588}') && !text.contains('\u{2592}') && transcript.len() < 64 * 1024 {
                transcript.push_str(text);
                transcript.push('\n');
            }
        };
        loop {
            let n = match stdout.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            for &b in &buf[..n] {
                if b == b'\r' || b == b'\n' {
                    if !pending.is_empty() {
                        handle_line(&pending, &mut transcript);
                        pending.clear();
                    }
                } else {
                    pending.push(b);
                }
            }
        }
        if !pending.is_empty() {
            handle_line(&pending, &mut transcript);
        }
    }

    finished.store(true, Ordering::SeqCst);
    let _ = watcher.join();
    let waited = match child.lock() {
        Ok(mut child) => child.wait(),
        Err(_) => return InstallOutcome::failed("winget didn't finish"),
    };
    if cancelled.load(Ordering::SeqCst) {
        log::info!("{} cancelled while downloading", app.id);
        return InstallOutcome::cancelled();
    }
    match waited {
        Ok(status) => {
            let code = status.code().unwrap_or(-1);
            let outcome = outcome_from(code, &transcript);
            if outcome.state == InstallState::Failed {
                let tail: String = transcript.lines().rev().take(6).collect::<Vec<_>>().join(" | ");
                log::warn!("{} failed with 0x{:08X}: {}", app.id, code as u32, tail);
            }
            outcome
        }
        Err(err) => InstallOutcome::failed(format!("winget didn't finish: {err}")),
    }
}

/// IDs (lower-case) of packages winget can see as installed.
pub fn installed_ids() -> anyhow::Result<HashSet<String>> {
    // A file per call: two checks at once (say, at startup and right after an
    // install) must not read or delete each other's file.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("windfox-export-{}-{n}.json", std::process::id()));
    let output = Command::new("winget")
        .arg("export")
        .arg("-o")
        .arg(&path)
        .args(["--accept-source-agreements", "--disable-interactivity"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    // winget exits non-zero when some installed apps aren't in any source,
    // but it still writes the file, so only the file matters.
    let text = std::fs::read_to_string(&path).map_err(|e| {
        anyhow::anyhow!("winget export failed (exit {:?}): {e}", output.status.code())
    })?;
    let _ = std::fs::remove_file(&path);
    parse_export(&text)
}

pub fn parse_export(text: &str) -> anyhow::Result<HashSet<String>> {
    let value: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
    let mut ids = HashSet::new();
    for source in value["Sources"].as_array().into_iter().flatten() {
        for package in source["Packages"].as_array().into_iter().flatten() {
            if let Some(id) = package["PackageIdentifier"].as_str() {
                ids.insert(id.to_ascii_lowercase());
            }
        }
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::catalog;

    #[test]
    fn builds_silent_exact_args() {
        let app = catalog().find("7zip.7zip").unwrap();
        let args = install_args(app);
        assert_eq!(&args[..6], ["install", "--id", "7zip.7zip", "--exact", "--source", "winget"]);
        assert!(args.contains(&"--silent".to_string()));
        assert!(args.contains(&"--disable-interactivity".to_string()));
    }

    #[test]
    fn store_apps_use_msstore_source() {
        let app = catalog().find("9WZDNCRFJ3TJ").unwrap();
        assert!(install_args(app).windows(2).any(|w| w == ["--source", "msstore"]));
    }

    #[test]
    fn maps_exit_codes() {
        assert_eq!(describe_exit_code(0).0, InstallState::Installed);
        assert_eq!(describe_exit_code(0x8A15_0061_u32 as i32).0, InstallState::AlreadyInstalled);
        assert_eq!(describe_exit_code(0x8A15_0109_u32 as i32).0, InstallState::RebootRequired);
        assert_eq!(describe_exit_code(0x8A15_0107_u32 as i32).1, "No internet connection");
        assert_eq!(describe_exit_code(1).0, InstallState::Failed);
    }

    #[test]
    fn failure_message_includes_hex_code() {
        let outcome = outcome_from(0x8A15_0105_u32 as i32, "");
        assert_eq!(outcome.message, "Not enough disk space (0x8A150105)");
    }

    #[test]
    fn detects_already_installed_from_output() {
        let outcome = outcome_from(-1, "Found an existing package already installed.");
        assert_eq!(outcome.state, InstallState::AlreadyInstalled);
    }

    #[test]
    fn parses_byte_progress_bars() {
        assert_eq!(parse_bytes("  ████▒▒▒▒  1.00 MB / 4.00 MB"), Some((1048576.0, 4194304.0)));
        assert_eq!(parse_bytes("██████ 1.5 GB / 2 GB").map(|(d, _)| d), Some(1.5 * 1024.0 * 1024.0 * 1024.0));
        assert_eq!(parse_bytes("Successfully verified installer hash"), None);
        assert_eq!(parse_bytes("a / b"), None);
    }

    #[test]
    fn parses_percent_bars() {
        assert_eq!(parse_percent("  ███▒▒▒  45%"), Some(45.0));
        assert_eq!(parse_percent("Installing 3 of 4"), None);
    }

    #[test]
    fn strips_vt_sequences() {
        assert_eq!(strip_vt("\u{1b}[38;5;75m███\u{1b}[0m  1 MB / 2 MB"), "███  1 MB / 2 MB");
    }

    #[test]
    fn tracks_download_then_install() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut t = ProgressTracker::default();
        assert_eq!(t.feed("Found Ollama [Ollama.Ollama] Version 0.40.21", at(0)), None);
        assert_eq!(t.feed("Downloading https://example.com/OllamaSetup.exe", at(10)).unwrap().message, "Downloading…");
        assert_eq!(t.stage(), Stage::Downloading);

        let first = t.feed("  ██▒▒▒▒▒▒  100 MB / 1.00 GB", at(500)).unwrap();
        assert_eq!(first.message, "Downloading 100 MB of 1.0 GB");
        assert!((first.fraction.unwrap() - 0.0977).abs() < 0.001);
        // Redraws inside the throttle window are dropped.
        assert_eq!(t.feed("  ██▒▒▒▒▒▒  110 MB / 1.00 GB", at(600)), None);
        // Two seconds later: 200 MB more, so about 100 MB/s.
        let later = t.feed("  ████▒▒▒▒  300 MB / 1.00 GB", at(2500)).unwrap();
        assert_eq!(later.message, "Downloading 300 MB of 1.0 GB · 100 MB/s");
        assert_eq!(later.downloaded_bytes, Some(300 * 1024 * 1024));
        assert_eq!(later.total_bytes, Some(1024 * 1024 * 1024));
        assert_eq!(later.bytes_per_second, Some(100 * 1024 * 1024));
        // Completion always gets through and drops the speed.
        let done = t.feed("  ████████  1.00 GB / 1.00 GB", at(2600)).unwrap();
        assert_eq!(done.message, "Downloading 1.0 GB of 1.0 GB");
        assert_eq!(done.fraction, Some(1.0));
        assert_eq!(done.bytes_per_second, None);

        let installing = t.feed("Starting package install...", at(2700)).unwrap();
        assert_eq!(installing, LiveStatus::new(Stage::Installing, "Installing…", None));
        assert_eq!(t.stage(), Stage::Installing);
        assert_eq!(t.feed("Starting package install...", at(3500)), None);
    }

    #[test]
    fn formats_sizes() {
        assert_eq!(format_size(1.9 * 1024.0 * 1024.0 * 1024.0), "1.9 GB");
        assert_eq!(format_size(640.0 * 1024.0 * 1024.0), "640 MB");
        assert_eq!(format_size(8.5 * 1024.0 * 1024.0), "8.5 MB");
        assert_eq!(format_size(2048.0), "2 KB");
    }

    #[test]
    fn parses_export_file() {
        let json = r#"{"Sources":[{"Packages":[{"PackageIdentifier":"Valve.Steam"},{"PackageIdentifier":"7zip.7zip"}],"SourceDetails":{"Name":"winget"}},{"Packages":[{"PackageIdentifier":"9WZDNCRFJ3TJ"}]}]}"#;
        let ids = parse_export(json).unwrap();
        assert!(ids.contains("valve.steam"));
        assert!(ids.contains("9wzdncrfj3tj"));
        assert_eq!(ids.len(), 3);
    }
}
