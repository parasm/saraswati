//! Where Hearth keeps its own data. One folder, removable in one step.
//!
//! `HEARTH_DATA_DIR` overrides the location (tests and the acceptance script use throwaway
//! folders so they never touch real conversations).

use std::path::PathBuf;

/// `%LOCALAPPDATA%\Hearth` on Windows, `~/.local/share/hearth` elsewhere.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("HEARTH_DATA_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join(if cfg!(windows) { "Hearth" } else { "hearth" })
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
