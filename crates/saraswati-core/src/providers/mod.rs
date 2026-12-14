//! Runtime-agnostic providers: one trait over streaming chat with tool calls.
//!
//! Adapters: Ollama (native API: pulls, loaded-model state, context settings), and any
//! OpenAI-compatible URL (llama.cpp's `llama-server`, LM Studio, TabbyAPI...). Everything above
//! this module speaks only the types here.

pub mod ollama;
pub mod openai;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("cannot reach {provider} at {url}: {detail}")]
    Unreachable { provider: String, url: String, detail: String },
    #[error("{provider} returned an error: {message}")]
    Api { provider: String, message: String },
    #[error("{provider} sent something unreadable: {detail}")]
    Protocol { provider: String, detail: String },
    #[error("the reply ended before it was complete")]
    Incomplete,
    #[error("cancelled")]
    Cancelled,
    #[error("{provider} does not support {what}")]
    Unsupported { provider: String, what: String },
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, ProviderError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant => "assistant",
            Role::Tool => "tool",
        }
    }

    pub fn parse(text: &str) -> Role {
        match text {
            "system" => Role::System,
            "assistant" => Role::Assistant,
            "tool" => Role::Tool,
            _ => Role::User,
        }
    }
}

/// A tool call the model asked for. `arguments` is always a JSON value, never a string of JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCall>,
    /// For tool messages: the call being answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
    /// Base64-encoded images on a user message.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
}

impl ChatMessage {
    pub fn text(role: Role, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
            thinking: None,
            tool_calls: Vec::new(),
            tool_call_id: None,
            tool_name: None,
            images: Vec::new(),
        }
    }

    pub fn tool_result(call: &ToolCall, content: impl Into<String>) -> Self {
        Self {
            role: Role::Tool,
            content: content.into(),
            thinking: None,
            tool_calls: Vec::new(),
            tool_call_id: Some(call.id.clone()),
            tool_name: Some(call.name.clone()),
            images: Vec::new(),
        }
    }
}

/// A tool offered to the model: name, description and a JSON Schema for its arguments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Debug, Clone, Default)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<ToolSpec>,
    /// `Some(false)` switches thinking off where the model allows it; `None` is the model default.
    pub think: Option<bool>,
    /// Context window to load the model with. Always set by Saraswati: the runtime default is too small.
    pub num_ctx: Option<u32>,
    pub temperature: Option<f32>,
    pub seed: Option<i64>,
    /// Cap on generated tokens.
    pub max_tokens: Option<u32>,
    /// How long the runtime keeps the model loaded afterwards (for example `10m`, `0`).
    pub keep_alive: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ChatEvent {
    Thinking(String),
    Content(String),
    ToolCall(ToolCall),
}

/// Measured figures for one reply. Durations are milliseconds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ChatStats {
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub load_ms: Option<f64>,
    pub prompt_eval_ms: Option<f64>,
    pub eval_ms: Option<f64>,
    pub total_ms: Option<f64>,
    /// Wall-clock time from sending the request to the first token of thinking or content.
    pub ttft_ms: Option<f64>,
    /// `stop`, `length`, `tool_calls`...
    pub done_reason: Option<String>,
}

impl ChatStats {
    pub fn tokens_per_sec(&self) -> Option<f64> {
        match (self.completion_tokens, self.eval_ms) {
            (Some(tokens), Some(ms)) if ms > 0.0 && tokens > 0 => Some(tokens as f64 / (ms / 1000.0)),
            _ => None,
        }
    }

    pub fn prompt_tokens_per_sec(&self) -> Option<f64> {
        match (self.prompt_tokens, self.prompt_eval_ms) {
            (Some(tokens), Some(ms)) if ms > 0.0 && tokens > 0 => Some(tokens as f64 / (ms / 1000.0)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelInfo {
    pub name: String,
    pub provider: String,
    pub size_bytes: Option<u64>,
    pub family: Option<String>,
    pub parameter_size: Option<String>,
    pub quantization: Option<String>,
    pub modified_at: Option<String>,
    pub digest: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelDetails {
    pub name: String,
    /// `tools`, `vision`, `thinking`, `completion`...
    pub capabilities: Vec<String>,
    /// The longest context the model was trained for.
    pub max_context: Option<u64>,
    /// Whether thinking can be switched off.
    pub thinking_optional: bool,
    pub license: Option<String>,
    pub parameter_size: Option<String>,
    pub quantization: Option<String>,
    pub family: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LoadedModel {
    pub name: String,
    pub provider: String,
    pub size_bytes: u64,
    pub size_vram_bytes: u64,
    pub context_length: Option<u64>,
    pub expires_at: Option<String>,
}

impl LoadedModel {
    /// Share of the loaded model that is on the GPU, 0 to 100.
    pub fn gpu_percent(&self) -> u32 {
        if self.size_bytes == 0 {
            return 0;
        }
        ((self.size_vram_bytes as f64 / self.size_bytes as f64) * 100.0).round().min(100.0) as u32
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PullProgress {
    pub status: String,
    pub digest: Option<String>,
    pub total: Option<u64>,
    pub completed: Option<u64>,
}

#[async_trait]
pub trait Provider: Send + Sync {
    /// `ollama`, `llamacpp` or `openai`.
    fn kind(&self) -> &'static str;
    /// The name this provider is configured under.
    fn name(&self) -> &str;
    fn base_url(&self) -> &str;

    /// Reachable? Returns the runtime's version string when it reports one.
    async fn health(&self) -> Result<String>;
    async fn list_models(&self) -> Result<Vec<ModelInfo>>;
    async fn show(&self, model: &str) -> Result<ModelDetails>;
    async fn loaded(&self) -> Result<Vec<LoadedModel>>;
    async fn unload(&self, model: &str) -> Result<()>;

    /// Streams a reply. Events go to `events` as they arrive; the final stats are returned.
    /// Dropping out through `cancel` closes the connection, which stops generation.
    async fn chat(
        &self,
        request: ChatRequest,
        events: mpsc::Sender<ChatEvent>,
        cancel: CancellationToken,
    ) -> Result<ChatStats>;

    async fn pull(
        &self,
        model: &str,
        progress: mpsc::Sender<PullProgress>,
        cancel: CancellationToken,
    ) -> Result<()> {
        let _ = (model, progress, cancel);
        Err(ProviderError::Unsupported { provider: self.name().into(), what: "pulling models".into() })
    }

    async fn delete(&self, model: &str) -> Result<()> {
        let _ = model;
        Err(ProviderError::Unsupported { provider: self.name().into(), what: "deleting models".into() })
    }

    /// Registers a local GGUF file under `name`.
    async fn import_gguf(&self, name: &str, path: &std::path::Path, system: Option<&str>) -> Result<()> {
        let _ = (name, path, system);
        Err(ProviderError::Unsupported { provider: self.name().into(), what: "importing GGUF files".into() })
    }
}

/// Runs a chat to completion and returns the whole reply (for tests, benchmarks and one-shot calls).
pub async fn chat_collect(provider: &dyn Provider, request: ChatRequest) -> Result<(ChatMessage, ChatStats)> {
    let (tx, mut rx) = mpsc::channel(256);
    let cancel = CancellationToken::new();
    let call = provider.chat(request, tx, cancel);
    let gather = async {
        let mut message = ChatMessage::text(Role::Assistant, "");
        let mut thinking = String::new();
        while let Some(event) = rx.recv().await {
            match event {
                ChatEvent::Thinking(text) => thinking.push_str(&text),
                ChatEvent::Content(text) => message.content.push_str(&text),
                ChatEvent::ToolCall(call) => message.tool_calls.push(call),
            }
        }
        if !thinking.is_empty() {
            message.thinking = Some(thinking);
        }
        message
    };
    let (stats, message) = tokio::join!(call, gather);
    Ok((message, stats?))
}

/// Shared HTTP client: no proxy for loopback, sensible timeouts for connecting (not for streaming).
pub(crate) fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(5))
        .no_proxy()
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

pub(crate) fn unreachable(provider: &str, url: &str, error: &reqwest::Error) -> ProviderError {
    ProviderError::Unreachable { provider: provider.into(), url: url.into(), detail: error.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_and_shares() {
        let stats = ChatStats { completion_tokens: Some(100), eval_ms: Some(2000.0), ..Default::default() };
        assert_eq!(stats.tokens_per_sec(), Some(50.0));
        assert_eq!(ChatStats::default().tokens_per_sec(), None);
        let loaded = LoadedModel { size_bytes: 1000, size_vram_bytes: 750, ..Default::default() };
        assert_eq!(loaded.gpu_percent(), 75);
        assert_eq!(LoadedModel::default().gpu_percent(), 0);
    }

    #[test]
    fn roles_round_trip() {
        for role in [Role::System, Role::User, Role::Assistant, Role::Tool] {
            assert_eq!(Role::parse(role.as_str()), role);
        }
    }
}
