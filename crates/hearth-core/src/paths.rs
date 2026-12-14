//! Where Hearth keeps its own data. One folder, removable in one step.
//!
//! `HEARTH_DATA_DIR` overrides the location (tests and the acceptance script use throwaway
//! folders so they never touch real conversations).

use std::path::PathBuf;

/// `~/.hearth` on every OS (next to `~/.ollama`). It is deliberately not the folder an installer
/// puts the program in, so removing or updating the app can never touch conversations or models.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("HEARTH_DATA_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    stable_dir()
}

pub fn db_path() -> PathBuf {
    data_dir().join("hearth.db")
}

/// MCP servers, in the common `mcpServers` shape.
pub fn mcp_config_path() -> PathBuf {
    data_dir().join("mcp.json")
}

/// Lab job logs and outputs.
pub fn jobs_dir() -> PathBuf {
    data_dir().join("jobs")
}

pub fn home_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// The one folder tools may write to by default: `~/hearth-workspace`.
pub fn default_workspace() -> PathBuf {
    home_dir().join("hearth-workspace")
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Hearth's fixed per-user folder (not affected by `HEARTH_DATA_DIR`): runtime PID files, logs,
/// and `install.json`.
pub fn stable_dir() -> PathBuf {
    home_dir().join(".hearth")
}

/// A path recorded by the release script in `install.json` (`project_dir`, `tools_dir`), so the
/// installed app finds the runtimes and the project folder without environment variables.
pub fn installed_path(key: &str) -> Option<PathBuf> {
    let text = std::fs::read_to_string(stable_dir().join("install.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let path = PathBuf::from(value.get(key)?.as_str()?);
    path.is_dir().then_some(path)
}
