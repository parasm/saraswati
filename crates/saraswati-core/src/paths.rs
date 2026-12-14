//! Where Saraswati keeps its own data. One folder, removable in one step.
//!
//! `SARASWATI_DATA_DIR` overrides the location (tests and the acceptance script use throwaway
//! folders so they never touch real conversations).

use std::path::PathBuf;

/// `~/.saraswati` on every OS (next to `~/.ollama`). It is deliberately not the folder an installer
/// puts the program in, so removing or updating the app can never touch conversations or models.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("SARASWATI_DATA_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    stable_dir()
}

pub fn db_path() -> PathBuf {
    data_dir().join("saraswati.db")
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

/// The one folder tools may write to by default: `~/saraswati-workspace`.
pub fn default_workspace() -> PathBuf {
    home_dir().join("saraswati-workspace")
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Saraswati's fixed per-user folder (not affected by `SARASWATI_DATA_DIR`): runtime PID files, logs,
/// and `install.json`.
pub fn stable_dir() -> PathBuf {
    home_dir().join(".saraswati")
}

/// A path recorded by the release script in `install.json` (`project_dir`, `tools_dir`), so the
/// installed app finds the runtimes and the project folder without environment variables.
pub fn installed_path(key: &str) -> Option<PathBuf> {
    let text = std::fs::read_to_string(stable_dir().join("install.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let path = PathBuf::from(value.get(key)?.as_str()?);
    path.is_dir().then_some(path)
}
