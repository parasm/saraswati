//! MCP client: Saraswati connects to Model Context Protocol servers over stdio (a child process) or
//! streamable HTTP, using `rmcp`, and offers their tools to the model.
//!
//! Servers are declared in `mcp.json` in the common `mcpServers` shape. Every MCP tool is
//! namespaced by its server (`<server>__<tool>`), belongs to the set `mcp:<server>`, and is in
//! the Ask tier until a person marks that exact tool "always allow".

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use rmcp::model::CallToolRequestParams;
use rmcp::service::{Peer, RoleClient, RunningService, ServiceExt};
use rmcp::transport::{StreamableHttpClientTransport, TokioChildProcess};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Mutex;

use crate::permissions::{Guard, Verdict};
use crate::providers::ToolSpec;
use crate::tools::{Tool, ToolContext, ToolOutput};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct McpServerConfig {
    /// stdio: the program to start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// streamable HTTP: the server's URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct McpConfig {
    #[serde(rename = "mcpServers", default)]
    pub servers: BTreeMap<String, McpServerConfig>,
}

impl McpConfig {
    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                serde_json::from_str(&text).map_err(|e| format!("{} is not valid: {e}", path.display()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("could not read {}: {e}", path.display())),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
    }
}

/// Server names become part of tool names, so they are limited to what model APIs accept.
pub fn valid_server_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && !name.contains("__")
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct McpStatus {
    pub name: String,
    /// `stdio` or `http`.
    pub transport: String,
    pub connected: bool,
    pub error: Option<String>,
    pub tools: Vec<String>,
    /// Shipped with Saraswati (the Sauron bridge) and not listed in `mcp.json`.
    pub builtin: bool,
}

type Client = RunningService<RoleClient, ()>;

struct Connection {
    client: Client,
    status: McpStatus,
}

#[derive(Default)]
pub struct McpManager {
    connections: Mutex<BTreeMap<String, Connection>>,
    failed: Mutex<BTreeMap<String, McpStatus>>,
}

/// The Sauron bridge binary that ships next to `saraswati`, if it is there.
pub fn sauron_bridge_binary() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let name = if cfg!(windows) { "saraswati-sauron-bridge.exe" } else { "saraswati-sauron-bridge" };
    let folder = exe.parent()?;
    // Beside the running program, or (installed layout, tool in `bin`) one folder up.
    [Some(folder), folder.parent()]
        .into_iter()
        .flatten()
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// `mcp.json` plus the servers Saraswati ships itself. A person's own `sauron` entry wins.
pub fn effective_config(path: &Path) -> Result<(McpConfig, Vec<String>), String> {
    let mut config = McpConfig::load(path)?;
    let mut builtin = Vec::new();
    if !config.servers.contains_key("sauron")
        && let Some(bridge) = sauron_bridge_binary()
    {
        config.servers.insert(
            "sauron".into(),
            McpServerConfig { command: Some(bridge.display().to_string()), ..Default::default() },
        );
        builtin.push("sauron".to_string());
    }
    Ok((config, builtin))
}

/// Finds a program the way a shell would. On Windows `npx` is `npx.cmd`, which cannot be started
/// directly, so batch shims are run through `cmd /C`.
fn build_command(config: &McpServerConfig) -> Result<tokio::process::Command, String> {
    let program = config.command.as_deref().ok_or("no command given")?;
    let mut resolved = PathBuf::from(program);
    let has_separator = program.contains('/') || program.contains('\\');
    if cfg!(windows) && !has_separator {
        let extensions = ["", ".exe", ".cmd", ".bat", ".com"];
        let path = std::env::var_os("PATH").unwrap_or_default();
        'search: for dir in std::env::split_paths(&path) {
            for extension in extensions {
                let candidate = dir.join(format!("{program}{extension}"));
                if candidate.is_file() {
                    resolved = candidate;
                    break 'search;
                }
            }
        }
    }
    let extension = resolved.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut command = if cfg!(windows) && (extension == "cmd" || extension == "bat") {
        let mut c = tokio::process::Command::new("cmd.exe");
        c.arg("/C").arg(&resolved);
        c
    } else {
        tokio::process::Command::new(&resolved)
    };
    command.args(&config.args);
    for (key, value) in &config.env {
        command.env(key, value);
    }
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW: a console server must not flash a window when started from the app.
        command.creation_flags(0x0800_0000);
    }
    Ok(command)
}

async fn connect(name: &str, config: &McpServerConfig) -> Result<Client, String> {
    let attempt = async {
        if let Some(url) = &config.url {
            let transport = StreamableHttpClientTransport::from_uri(url.clone());
            ().serve(transport).await.map_err(|e| format!("could not connect to {url}: {e}"))
        } else {
            let command = build_command(config)?;
            let (transport, _stderr) =
                TokioChildProcess::builder(command).stderr(std::process::Stdio::null()).spawn().map_err(
                    |e| format!("could not start `{}`: {e}", config.command.as_deref().unwrap_or_default()),
                )?;
            ().serve(transport)
                .await
                .map_err(|e| format!("the server did not complete the MCP handshake: {e}"))
        }
    };
    match tokio::time::timeout(Duration::from_secs(20), attempt).await {
        Ok(result) => result,
        Err(_) => Err(format!("`{name}` did not answer within 20 seconds")),
    }
}

impl McpManager {
    /// Connects every enabled server and returns the tools they offer. Servers that fail are
    /// reported in `status()`; they never stop the others.
    pub async fn connect_all(&self, config: &McpConfig, builtin: &[String]) -> Vec<Arc<dyn Tool>> {
        let mut tools: Vec<Arc<dyn Tool>> = Vec::new();
        for (name, server) in &config.servers {
            let transport = if server.url.is_some() { "http" } else { "stdio" }.to_string();
            let is_builtin = builtin.contains(name);
            let fail = |error: String| McpStatus {
                name: name.clone(),
                transport: transport.clone(),
                connected: false,
                error: Some(error),
                tools: Vec::new(),
                builtin: is_builtin,
            };
            if server.disabled {
                continue;
            }
            if !valid_server_name(name) {
                self.failed.lock().await.insert(
                    name.clone(),
                    fail(
                        "server names may only contain letters, digits, dashes and single underscores".into(),
                    ),
                );
                continue;
            }
            if self.connections.lock().await.contains_key(name) {
                continue;
            }
            let client = match connect(name, server).await {
                Ok(client) => client,
                Err(error) => {
                    self.failed.lock().await.insert(name.clone(), fail(error));
                    continue;
                }
            };
            let listed = match tokio::time::timeout(Duration::from_secs(20), client.peer().list_all_tools())
                .await
            {
                Ok(Ok(listed)) => listed,
                Ok(Err(e)) => {
                    self.failed.lock().await.insert(name.clone(), fail(format!("could not list tools: {e}")));
                    continue;
                }
                Err(_) => {
                    self.failed.lock().await.insert(name.clone(), fail("listing tools timed out".into()));
                    continue;
                }
            };
            let mut names = Vec::new();
            for tool in listed {
                let full_name = format!("{name}__{}", tool.name);
                names.push(full_name.clone());
                tools.push(Arc::new(McpTool {
                    server: name.clone(),
                    remote_name: tool.name.to_string(),
                    spec: ToolSpec {
                        name: full_name,
                        description: tool
                            .description
                            .as_ref()
                            .map(|d| d.to_string())
                            .unwrap_or_else(|| format!("Tool `{}` from the MCP server `{name}`", tool.name)),
                        parameters: Value::Object((*tool.input_schema).clone()),
                    },
                    peer: client.peer().clone(),
                }));
            }
            self.failed.lock().await.remove(name);
            self.connections.lock().await.insert(
                name.clone(),
                Connection {
                    client,
                    status: McpStatus {
                        name: name.clone(),
                        transport,
                        connected: true,
                        error: None,
                        tools: names,
                        builtin: is_builtin,
                    },
                },
            );
        }
        tools
    }

    pub async fn status(&self) -> Vec<McpStatus> {
        let mut all: Vec<McpStatus> =
            self.connections.lock().await.values().map(|c| c.status.clone()).collect();
        all.extend(self.failed.lock().await.values().cloned());
        all.sort_by(|a, b| a.name.cmp(&b.name));
        all
    }

    /// Closes every connection (child processes exit when their stdio closes).
    pub async fn disconnect_all(&self) {
        let connections = std::mem::take(&mut *self.connections.lock().await);
        for (_, connection) in connections {
            let _ = tokio::time::timeout(Duration::from_secs(3), connection.client.cancel()).await;
        }
        self.failed.lock().await.clear();
    }
}

struct McpTool {
    server: String,
    remote_name: String,
    spec: ToolSpec,
    peer: Peer<RoleClient>,
}

#[async_trait]
impl Tool for McpTool {
    fn spec(&self) -> ToolSpec {
        self.spec.clone()
    }

    fn set(&self) -> String {
        format!("mcp:{}", self.server)
    }

    fn approval_key(&self, arguments: &Value) -> String {
        // A tool that takes an action id (the Sauron bridge's `run_action`) is approved per action.
        match (self.remote_name.as_str(), arguments.get("id").and_then(Value::as_str)) {
            ("run_action", Some(id)) => format!("{}:{id}", self.spec.name),
            _ => self.spec.name.clone(),
        }
    }

    fn classify(&self, _arguments: &Value, _guard: &Guard) -> Verdict {
        // Saraswati cannot see what an MCP tool does, so every call needs a person's approval unless
        // that exact tool was marked "always allow".
        Verdict::ask(format!("a tool from the MCP server `{}`", self.server))
    }

    async fn run(&self, arguments: &Value, context: &ToolContext) -> ToolOutput {
        let object = match arguments {
            Value::Object(object) => object.clone(),
            Value::Null => serde_json::Map::new(),
            other => return ToolOutput::error(format!("arguments must be an object, got {other}")),
        };
        let request = CallToolRequestParams::new(self.remote_name.clone()).with_arguments(object);
        let call = self.peer.call_tool(request);
        let result = tokio::select! {
            _ = context.cancel.cancelled() => return ToolOutput::error("cancelled"),
            result = tokio::time::timeout(Duration::from_secs(120), call) => result,
        };
        let result = match result {
            Err(_) => return ToolOutput::error("the MCP server did not answer within 120 seconds"),
            Ok(Err(e)) => return ToolOutput::error(format!("the MCP server reported: {e}")),
            Ok(Ok(result)) => result,
        };
        let mut parts: Vec<String> = Vec::new();
        for block in &result.content {
            match block.as_text() {
                Some(text) => parts.push(text.text.clone()),
                None => parts.push("[non-text content omitted]".into()),
            }
        }
        if parts.is_empty()
            && let Some(structured) = &result.structured_content
        {
            parts.push(structured.to_string());
        }
        let content = parts.join("\n");
        let is_error = result.is_error.unwrap_or(false);
        let summary = if is_error {
            format!("error from {}", self.server)
        } else {
            format!("{} character(s) from {}", content.chars().count(), self.server)
        };
        ToolOutput {
            content: if content.is_empty() { "(empty result)".into() } else { content },
            summary,
            is_error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_uses_the_common_shape() {
        let text = r#"{ "mcpServers": {
            "files": { "command": "npx", "args": ["-y", "some-server"], "env": { "A": "1" } },
            "remote": { "url": "http://127.0.0.1:9000/mcp", "disabled": true }
        } }"#;
        let config: McpConfig = serde_json::from_str(text).unwrap();
        assert_eq!(config.servers["files"].args, ["-y", "some-server"]);
        assert_eq!(config.servers["files"].env["A"], "1");
        assert!(config.servers["remote"].disabled);
        let back = serde_json::to_value(&config).unwrap();
        assert!(back["mcpServers"]["remote"]["url"].is_string());
        assert!(back["mcpServers"]["files"].get("url").is_none());
    }

    #[test]
    fn missing_file_is_an_empty_config_and_saving_round_trips() {
        let dir = std::env::temp_dir().join(format!("saraswati-mcp-{}", uuid::Uuid::new_v4()));
        let path = dir.join("mcp.json");
        assert_eq!(McpConfig::load(&path).unwrap(), McpConfig::default());
        let mut config = McpConfig::default();
        config
            .servers
            .insert("test".into(), McpServerConfig { command: Some("x".into()), ..Default::default() });
        config.save(&path).unwrap();
        assert_eq!(McpConfig::load(&path).unwrap(), config);
        std::fs::write(&path, "{ nope").unwrap();
        assert!(McpConfig::load(&path).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn server_names_are_restricted() {
        assert!(valid_server_name("sauron") && valid_server_name("my-server_2"));
        for bad in ["", "a b", "a__b", "a.b", "a/b", &"x".repeat(40)] {
            assert!(!valid_server_name(bad), "{bad}");
        }
    }

    #[tokio::test]
    async fn a_server_that_cannot_start_is_reported_not_fatal() {
        let manager = McpManager::default();
        let mut config = McpConfig::default();
        config.servers.insert(
            "ghost".into(),
            McpServerConfig { command: Some("saraswati-no-such-program-xyz".into()), ..Default::default() },
        );
        config
            .servers
            .insert("bad name".into(), McpServerConfig { command: Some("x".into()), ..Default::default() });
        config.servers.insert(
            "off".into(),
            McpServerConfig { command: Some("x".into()), disabled: true, ..Default::default() },
        );
        let tools = manager.connect_all(&config, &[]).await;
        assert!(tools.is_empty());
        let status = manager.status().await;
        assert_eq!(status.len(), 2, "the disabled server is not listed as failed");
        assert!(status.iter().all(|s| !s.connected && s.error.is_some()));
    }
}
