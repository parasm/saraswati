//! Typed settings, stored as JSON values in the SQLite `settings` table.
//!
//! Tools can never reach this (the data folder is off limits to them), so permissions can only
//! be changed by a person through the CLI, the API or the UI.

use serde::{Deserialize, Serialize};

use crate::permissions::Policy;
use crate::store::{Result, Store};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderConfig {
    pub name: String,
    /// `ollama`, `llamacpp` or `openai`.
    pub kind: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    /// Saraswati starts and stops this runtime itself (from `tools/`).
    #[serde(default)]
    pub managed: bool,
}

pub fn default_providers() -> Vec<ProviderConfig> {
    vec![
        ProviderConfig {
            name: "ollama".into(),
            kind: "ollama".into(),
            url: crate::providers::ollama::DEFAULT_URL.into(),
            api_key: None,
            managed: true,
        },
        ProviderConfig {
            name: "llamacpp".into(),
            kind: "llamacpp".into(),
            url: "http://127.0.0.1:8181".into(),
            api_key: None,
            managed: true,
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ServerSettings {
    pub port: u16,
    /// Off by default. When on, the server also binds the Tailscale interface (never 0.0.0.0).
    #[serde(default)]
    pub remote_access: bool,
    /// Off by default. When on, the server also binds this computer's own address on the local
    /// network (for example 192.168.1.20), so a phone on the same Wi-Fi can open the UI.
    #[serde(default)]
    pub lan_access: bool,
    /// Bearer token every API call must carry. Generated on first run.
    pub token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UiSettings {
    pub theme: String,
    /// 1.0 is normal; larger for a TV across the room.
    pub scale: f64,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self { theme: "dark".into(), scale: 1.0 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Preset {
    pub name: String,
    pub prompt: String,
}

pub fn default_presets() -> Vec<Preset> {
    vec![
        Preset { name: "Default".into(), prompt: String::new() },
        Preset {
            name: "Concise".into(),
            prompt: "Answer briefly and directly. Skip preamble. Use a list only when the content is a list."
                .into(),
        },
        Preset {
            name: "Coder".into(),
            prompt: "You are helping with programming. Give working code first, then a short explanation. \
                     State assumptions. Prefer the standard library."
                .into(),
        },
        Preset {
            name: "Tutor".into(),
            prompt:
                "Explain step by step for someone learning the topic. Define terms when they first appear \
                     and finish with one question that checks understanding."
                    .into(),
        },
    ]
}

/// The tool sets a new conversation starts with. Kept short on purpose: small models get worse
/// as the tool list grows.
pub const DEFAULT_TOOL_SETS: &str = "files,system,apps";

#[derive(Clone)]
pub struct Settings {
    store: Store,
}

impl Settings {
    pub fn new(store: Store) -> Self {
        Self { store }
    }

    pub fn providers(&self) -> Result<Vec<ProviderConfig>> {
        Ok(self.store.get_setting("providers")?.unwrap_or_else(default_providers))
    }

    pub fn set_providers(&self, providers: &[ProviderConfig]) -> Result<()> {
        self.store.set_setting("providers", &providers)
    }

    pub fn default_model(&self) -> Result<Option<String>> {
        self.store.get_setting("default_model")
    }

    pub fn set_default_model(&self, model: &str) -> Result<()> {
        self.store.set_setting("default_model", &model)
    }

    /// The policy, falling back to the brief's defaults (with the current folder as the project folder).
    pub fn policy(&self) -> Result<Policy> {
        match self.store.get_setting("policy")? {
            Some(policy) => Ok(policy),
            None => Ok(Policy::defaults(project_dir().as_deref())),
        }
    }

    pub fn set_policy(&self, policy: &Policy) -> Result<()> {
        self.store.set_setting("policy", policy)
    }

    /// Server settings; creates and saves a token the first time.
    pub fn server(&self) -> Result<ServerSettings> {
        if let Some(server) = self.store.get_setting::<ServerSettings>("server")? {
            return Ok(server);
        }
        let server =
            ServerSettings { port: 7777, remote_access: false, lan_access: false, token: new_token() };
        self.store.set_setting("server", &server)?;
        Ok(server)
    }

    pub fn set_server(&self, server: &ServerSettings) -> Result<()> {
        self.store.set_setting("server", server)
    }

    pub fn ui(&self) -> Result<UiSettings> {
        Ok(self.store.get_setting("ui")?.unwrap_or_default())
    }

    pub fn set_ui(&self, ui: &UiSettings) -> Result<()> {
        self.store.set_setting("ui", ui)
    }

    pub fn presets(&self) -> Result<Vec<Preset>> {
        Ok(self.store.get_setting("presets")?.unwrap_or_else(default_presets))
    }

    pub fn set_presets(&self, presets: &[Preset]) -> Result<()> {
        self.store.set_setting("presets", &presets)
    }

    pub fn max_steps(&self) -> Result<u32> {
        Ok(self.store.get_setting("max_steps")?.unwrap_or(8))
    }

    pub fn set_max_steps(&self, steps: u32) -> Result<()> {
        self.store.set_setting("max_steps", &steps.clamp(1, 32))
    }
}

/// The Saraswati repository, when the program runs from inside it (`SARASWATI_PROJECT_DIR` overrides).
pub fn project_dir() -> Option<std::path::PathBuf> {
    if let Some(dir) = std::env::var_os("SARASWATI_PROJECT_DIR").filter(|d| !d.is_empty()) {
        return Some(dir.into());
    }
    let exe = std::env::current_exe().ok()?;
    let mut dir = exe.parent()?;
    for _ in 0..5 {
        if dir.join("BRIEF.md").is_file() && dir.join("Cargo.toml").is_file() {
            return Some(dir.to_path_buf());
        }
        match dir.parent() {
            Some(parent) => dir = parent,
            None => break,
        }
    }
    crate::paths::installed_path("project_dir")
}

fn new_token() -> String {
    format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_then_saved_values() {
        let settings = Settings::new(Store::in_memory().unwrap());
        assert_eq!(settings.providers().unwrap()[0].kind, "ollama");
        assert_eq!(settings.max_steps().unwrap(), 8);
        assert_eq!(settings.ui().unwrap().theme, "dark");
        assert!(settings.default_model().unwrap().is_none());

        let first = settings.server().unwrap();
        assert_eq!(first.token.len(), 64);
        assert!(!first.remote_access, "remote access is off by default");
        assert!(!first.lan_access, "local-network access is off by default");
        assert_eq!(settings.server().unwrap().token, first.token, "the token is stable once made");

        settings.set_default_model("small:latest").unwrap();
        assert_eq!(settings.default_model().unwrap().as_deref(), Some("small:latest"));
        settings.set_max_steps(500).unwrap();
        assert_eq!(settings.max_steps().unwrap(), 32);

        let mut policy = settings.policy().unwrap();
        policy.always_allow.insert("mcp:test:echo".into());
        settings.set_policy(&policy).unwrap();
        assert!(settings.policy().unwrap().always_allow.contains("mcp:test:echo"));
    }
}
