//! Talking to the installed Sauron: where it lives, whether it is running, and handing it a link.
//!
//! The only thing ever started is `sauron.exe --deeplink "sauron://..."`. Sauron's files are read
//! (to see the hand-off file go away, and the version line in its log) and never written.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// What every tool answers on a system that is not Windows.
pub const NOT_WINDOWS: &str = "Sauron is a Windows program and was not found here";

/// The process name of the running launcher.
pub const PROCESS_NAME: &str = "sauron.exe";

/// Overrides where `sauron.exe` is looked for (used by tests).
pub const EXE_OVERRIDE_VAR: &str = "SARASWATI_SAURON_EXE";

/// How long the short-lived `--deeplink` process may take to write the link and exit.
const HAND_OFF_EXIT_TIMEOUT: Duration = Duration::from_secs(10);

/// How long the running Sauron has to pick the link up.
const CONSUME_TIMEOUT: Duration = Duration::from_secs(5);

const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// One link at a time: Sauron has a single hand-off file.
static HAND_OFF: Mutex<()> = Mutex::new(());

fn non_empty(value: Option<OsString>) -> Option<OsString> {
    value.filter(|v| !v.is_empty())
}

/// `SARASWATI_SAURON_EXE` if set, else `%LOCALAPPDATA%\Programs\Sauron\sauron.exe`.
pub fn exe_path_from(override_exe: Option<OsString>, local_app_data: Option<OsString>) -> Option<PathBuf> {
    if let Some(path) = non_empty(override_exe) {
        return Some(PathBuf::from(path));
    }
    non_empty(local_app_data).map(|dir| PathBuf::from(dir).join("Programs").join("Sauron").join("sauron.exe"))
}

/// `%APPDATA%\Sauron`.
pub fn data_dir_from(app_data: Option<OsString>) -> Option<PathBuf> {
    non_empty(app_data).map(|dir| PathBuf::from(dir).join("Sauron"))
}

pub fn pending_file_in(data_dir: &Path) -> PathBuf {
    data_dir.join("pending-deeplink.txt")
}

fn exe_path() -> Option<PathBuf> {
    exe_path_from(std::env::var_os(EXE_OVERRIDE_VAR), std::env::var_os("LOCALAPPDATA"))
}

fn data_dir() -> Option<PathBuf> {
    data_dir_from(std::env::var_os("APPDATA"))
}

/// Process ids of every running `sauron.exe`.
#[cfg(windows)]
pub fn running_pids() -> Vec<u32> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut system = System::new();
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let mut pids: Vec<u32> = system
        .processes()
        .iter()
        .filter(|(_, process)| process.name().to_string_lossy().eq_ignore_ascii_case(PROCESS_NAME))
        .map(|(pid, _)| pid.as_u32())
        .collect();
    pids.sort_unstable();
    pids
}

#[cfg(not(windows))]
pub fn running_pids() -> Vec<u32> {
    Vec::new()
}

/// Finds the version in Sauron's own log, which starts with `Sauron <version> starting`.
pub fn version_from_log(log: &str) -> Option<String> {
    log.lines().rev().find_map(|line| {
        let rest = line.split_once("Sauron ")?.1;
        let version = rest.strip_suffix(" starting")?.trim();
        let plausible = !version.is_empty()
            && version.len() <= 40
            && version.starts_with(|c: char| c.is_ascii_digit())
            && version.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'));
        plausible.then(|| version.to_string())
    })
}

fn read_version(data_dir: &Path) -> Option<String> {
    let log = data_dir.join("sauron.log");
    // A log this size is not the short start-up log the version line lives in.
    if std::fs::metadata(&log).ok()?.len() > 4 * 1024 * 1024 {
        return None;
    }
    version_from_log(&String::from_utf8_lossy(&std::fs::read(&log).ok()?))
}

/// The `status` tool: installed, running, paths, version. Changes nothing.
pub fn status() -> Result<String, String> {
    if !cfg!(windows) {
        return Err(NOT_WINDOWS.to_string());
    }
    let mut lines = Vec::new();
    let installed = match exe_path() {
        Some(exe) if exe.is_file() => {
            lines.push(format!("installed: yes ({})", exe.display()));
            true
        }
        Some(exe) => {
            lines.push(format!("installed: no (nothing at {})", exe.display()));
            false
        }
        None => {
            lines.push("installed: unknown (LOCALAPPDATA is not set)".to_string());
            false
        }
    };
    if std::env::var_os(EXE_OVERRIDE_VAR).is_some_and(|v| !v.is_empty()) {
        lines.push(format!("note: the program path comes from {EXE_OVERRIDE_VAR}"));
    }
    let pids = running_pids();
    let running = !pids.is_empty();
    if running {
        let list: Vec<String> = pids.iter().map(u32::to_string).collect();
        lines.push(format!("running: yes (pid {})", list.join(", ")));
    } else {
        lines.push("running: no (the bridge never starts Sauron; start it yourself to use it)".to_string());
    }
    match data_dir() {
        Some(dir) => {
            let version = read_version(&dir).unwrap_or_else(|| "not readable".to_string());
            lines.push(format!("version: {version} (from the start line of sauron.log)"));
            lines.push(format!("data folder: {}", dir.display()));
            let pending = pending_file_in(&dir);
            let state =
                if pending.exists() { "present: a link is waiting" } else { "absent: nothing waiting" };
            lines.push(format!("hand-off file: {} ({state})", pending.display()));
        }
        None => lines.push("data folder: unknown (APPDATA is not set)".to_string()),
    }
    lines.push(
        if installed && running {
            "ready: yes. Actions are sent as sauron:// links to the running Sauron."
        } else {
            "ready: no. Actions will be refused until Sauron is installed and running."
        }
        .to_string(),
    );
    Ok(lines.join("\n"))
}

/// Waits until `path` is gone. Returns how long that took, or `None` if it is still there after
/// `timeout`.
pub fn wait_until_gone(path: &Path, timeout: Duration, poll: Duration) -> Option<Duration> {
    let started = Instant::now();
    loop {
        if !path.exists() {
            return Some(started.elapsed());
        }
        if started.elapsed() >= timeout {
            return None;
        }
        std::thread::sleep(poll);
    }
}

/// Hands `url` to the running Sauron and reports whether it took it.
///
/// Refuses when Sauron is not installed or not running: `--deeplink` without a running instance
/// would start a new, visible one, and starting Sauron is not the bridge's business.
pub fn deliver(url: &str) -> Result<String, String> {
    if !cfg!(windows) {
        return Err(NOT_WINDOWS.to_string());
    }
    if !url.starts_with("sauron://") {
        return Err(format!("Refused: `{url}` is not a sauron:// link."));
    }
    let exe = exe_path().ok_or("Sauron could not be located: LOCALAPPDATA is not set.")?;
    if !exe.is_file() {
        return Err(format!("Sauron is not installed: there is no program at {}.", exe.display()));
    }
    let pending = pending_file_in(&data_dir().ok_or("Sauron's data folder is unknown: APPDATA is not set.")?);

    let _one_at_a_time = HAND_OFF.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if running_pids().is_empty() {
        return Err(format!(
            "Sauron is not running (no process named {PROCESS_NAME}), so nothing was sent. The bridge does \
             not start Sauron; start it yourself and try again."
        ));
    }

    let mut command = Command::new(&exe);
    // The child must not inherit this server's stdout: that pipe carries the MCP protocol.
    command.arg("--deeplink").arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console window may flash while the link is handed over.
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().map_err(|e| format!("Could not start {}: {e}", exe.display()))?;

    let started = Instant::now();
    let exit = loop {
        match child.try_wait() {
            Ok(Some(exit)) => break exit,
            Ok(None) if started.elapsed() >= HAND_OFF_EXIT_TIMEOUT => {
                // Deliberately not killed: stopping a Sauron process is never the bridge's call.
                return Err(format!(
                    "`{} --deeplink` (pid {}) did not exit within {} seconds, so the hand-off is unconfirmed. \
                     It was left running.",
                    exe.display(),
                    child.id(),
                    HAND_OFF_EXIT_TIMEOUT.as_secs()
                ));
            }
            Ok(None) => std::thread::sleep(POLL_INTERVAL),
            Err(e) => return Err(format!("Could not wait for `{} --deeplink`: {e}", exe.display())),
        }
    };
    if !exit.success() {
        return Err(format!(
            "`{} --deeplink` failed ({exit}); the link `{url}` was not handed over.",
            exe.display()
        ));
    }

    match wait_until_gone(&pending, CONSUME_TIMEOUT, POLL_INTERVAL) {
        Some(_) => Ok(format!(
            "`{url}` was accepted by the running Sauron (it consumed the hand-off file). Sauron does not \
             report whether the action itself worked."
        )),
        None => Err(format!(
            "The running Sauron did not pick up `{url}` within {} seconds: {} is still there. The file \
             was left alone, so Sauron may still handle the link later.",
            CONSUME_TIMEOUT.as_secs(),
            pending.display()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(text: &str) -> Option<OsString> {
        Some(OsString::from(text))
    }

    #[test]
    fn the_exe_is_under_local_app_data_by_default() {
        let path = exe_path_from(None, os("base")).unwrap();
        assert_eq!(path, Path::new("base").join("Programs").join("Sauron").join("sauron.exe"));
        assert_eq!(exe_path_from(os(""), os("base")).unwrap(), path, "an empty override is ignored");
        assert_eq!(exe_path_from(None, None), None);
        assert_eq!(exe_path_from(None, os("")), None);
    }

    #[test]
    fn the_override_wins() {
        assert_eq!(
            exe_path_from(os("elsewhere/fake.exe"), os("base")).unwrap(),
            Path::new("elsewhere/fake.exe")
        );
        assert_eq!(exe_path_from(os("elsewhere/fake.exe"), None).unwrap(), Path::new("elsewhere/fake.exe"));
    }

    #[test]
    fn the_hand_off_file_is_in_the_data_folder() {
        let dir = data_dir_from(os("roaming")).unwrap();
        assert_eq!(dir, Path::new("roaming").join("Sauron"));
        assert_eq!(pending_file_in(&dir), Path::new("roaming").join("Sauron").join("pending-deeplink.txt"));
        assert_eq!(data_dir_from(None), None);
        assert_eq!(data_dir_from(os("")), None);
    }

    #[test]
    fn the_version_is_read_from_the_newest_start_line() {
        let log = "17:18:31 [INFO] Sauron 0.1.0 starting\n17:18:31 [INFO] registered 7 hotkeys\n";
        assert_eq!(version_from_log(log).as_deref(), Some("0.1.0"));
        let two = "01:00:00 [INFO] Sauron 0.1.0 starting\n02:00:00 [INFO] Sauron 0.2.0-beta.1 starting\n";
        assert_eq!(version_from_log(two).as_deref(), Some("0.2.0-beta.1"));
        assert_eq!(version_from_log("12:00:00 [INFO] deeplink received\n"), None);
        assert_eq!(version_from_log("12:00:00 [INFO] Sauron is starting\n"), None);
        assert_eq!(version_from_log(""), None);
    }

    #[test]
    fn waiting_for_the_hand_off_file() {
        let dir = std::env::temp_dir().join(format!("saraswati-sauron-bridge-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pending = pending_file_in(&dir);
        let poll = Duration::from_millis(5);

        // Not there: consumed already.
        assert!(wait_until_gone(&pending, Duration::from_millis(200), poll).is_some());

        // There and never taken: a clear failure after the timeout.
        std::fs::write(&pending, "sauron://open").unwrap();
        assert!(wait_until_gone(&pending, Duration::from_millis(60), poll).is_none());

        // Taken a moment later, as the running Sauron does.
        let to_remove = pending.clone();
        let consumer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(40));
            std::fs::remove_file(to_remove).unwrap();
        });
        assert!(wait_until_gone(&pending, Duration::from_secs(5), poll).is_some());
        consumer.join().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(not(windows))]
    #[test]
    fn nothing_works_off_windows() {
        assert_eq!(status().unwrap_err(), NOT_WINDOWS);
        assert_eq!(deliver("sauron://open").unwrap_err(), NOT_WINDOWS);
        assert!(running_pids().is_empty());
    }
}
