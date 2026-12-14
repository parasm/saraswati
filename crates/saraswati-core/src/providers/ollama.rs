//! Ollama adapter over its native API (`/api/chat`, `/api/tags`, `/api/ps`, `/api/pull`, ...).
//!
//! Shapes follow docs.ollama.com as read on 2026-12-13 (see `docs/research/toolchain.md`):
//! NDJSON streaming, tool-call arguments as JSON objects, tool results as `role: "tool"` with
//! `tool_name`, thinking in a separate `message.thinking` field.

use std::path::Path;
use std::pin::Pin;
use std::time::Instant;

use async_trait::async_trait;
use futures_util::{Stream, StreamExt};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::{
    ChatEvent, ChatMessage, ChatRequest, ChatStats, LoadedModel, ModelDetails, ModelInfo, Provider,
    ProviderError, PullProgress, Result, Role, ToolCall, http_client, unreachable,
};

pub const DEFAULT_URL: &str = "http://127.0.0.1:11434";

pub struct Ollama {
    name: String,
    base_url: String,
    client: reqwest::Client,
}

type ByteStream = Pin<Box<dyn Stream<Item = reqwest::Result<bytes::Bytes>> + Send>>;

/// Reads one JSON object per line. An `{"error": ...}` line becomes an error.
struct NdjsonReader {
    provider: String,
    stream: ByteStream,
    buffer: Vec<u8>,
    ended: bool,
}

impl NdjsonReader {
    async fn next(&mut self, cancel: &CancellationToken) -> Result<Option<Value>> {
        loop {
            if let Some(newline) = self.buffer.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = self.buffer.drain(..=newline).collect();
                if let Some(value) = self.parse(&line)? {
                    return Ok(Some(value));
                }
                continue;
            }
            if self.ended {
                let rest = std::mem::take(&mut self.buffer);
                return self.parse(&rest);
            }
            let chunk = tokio::select! {
                _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
                chunk = self.stream.next() => chunk,
            };
            match chunk {
                Some(Ok(bytes)) => self.buffer.extend_from_slice(&bytes),
                Some(Err(e)) => {
                    return Err(ProviderError::Api {
                        provider: self.provider.clone(),
                        message: format!("stream broke: {e}"),
                    });
                }
                None => self.ended = true,
            }
        }
    }

    fn parse(&self, line: &[u8]) -> Result<Option<Value>> {
        let text = String::from_utf8_lossy(line);
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        let value: Value = serde_json::from_str(text).map_err(|e| ProviderError::Protocol {
            provider: self.provider.clone(),
            detail: e.to_string(),
        })?;
        if let Some(error) = value.get("error").and_then(Value::as_str) {
            return Err(ProviderError::Api { provider: self.provider.clone(), message: error.to_string() });
        }
        Ok(Some(value))
    }
}

impl Ollama {
    pub fn new(name: impl Into<String>, base_url: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            base_url: base_url.into().trim_end_matches('/').to_string(),
            client: http_client(),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    fn api_error(&self, message: impl Into<String>) -> ProviderError {
        ProviderError::Api { provider: self.name.clone(), message: message.into() }
    }

    async fn get_json(&self, path: &str) -> Result<Value> {
        let url = self.url(path);
        let response = self.client.get(&url).send().await.map_err(|e| unreachable(&self.name, &url, &e))?;
        self.read_json(response).await
    }

    async fn post_json(&self, path: &str, body: &Value) -> Result<Value> {
        let url = self.url(path);
        let response =
            self.client.post(&url).json(body).send().await.map_err(|e| unreachable(&self.name, &url, &e))?;
        self.read_json(response).await
    }

    async fn read_json(&self, response: reqwest::Response) -> Result<Value> {
        let status = response.status();
        let text = response.text().await.map_err(|e| self.api_error(e.to_string()))?;
        if !status.is_success() {
            return Err(self.api_error(error_text(&text, status.as_u16())));
        }
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text)
            .map_err(|e| ProviderError::Protocol { provider: self.name.clone(), detail: e.to_string() })
    }

    /// POSTs and returns a reader over the NDJSON lines of the reply.
    async fn open_stream(
        &self,
        path: &str,
        body: &Value,
        cancel: &CancellationToken,
    ) -> Result<NdjsonReader> {
        let url = self.url(path);
        let send = self.client.post(&url).json(body).send();
        let response = tokio::select! {
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
            response = send => response.map_err(|e| unreachable(&self.name, &url, &e))?,
        };
        let status = response.status();
        if !status.is_success() {
            let text = response.text().await.unwrap_or_default();
            return Err(self.api_error(error_text(&text, status.as_u16())));
        }
        Ok(NdjsonReader {
            provider: self.name.clone(),
            stream: Box::pin(response.bytes_stream()),
            buffer: Vec::new(),
            ended: false,
        })
    }
}

fn error_text(body: &str, status: u16) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_else(|| format!("HTTP {status}: {}", body.trim()))
}

fn nanos_to_ms(value: &Value, key: &str) -> Option<f64> {
    value.get(key).and_then(Value::as_f64).map(|ns| ns / 1_000_000.0)
}

/// Saraswati's messages in Ollama's shape.
pub(crate) fn to_wire(messages: &[ChatMessage]) -> Vec<Value> {
    messages
        .iter()
        .map(|m| {
            let mut out = json!({ "role": m.role.as_str(), "content": m.content });
            if let Some(thinking) = m.thinking.as_ref().filter(|t| !t.is_empty()) {
                out["thinking"] = json!(thinking);
            }
            if !m.images.is_empty() {
                out["images"] = json!(m.images);
            }
            if !m.tool_calls.is_empty() {
                out["tool_calls"] = Value::Array(
                    m.tool_calls
                        .iter()
                        .enumerate()
                        .map(|(index, call)| {
                            json!({
                                "id": call.id,
                                "type": "function",
                                "function": { "index": index, "name": call.name, "arguments": call.arguments }
                            })
                        })
                        .collect(),
                );
            }
            if m.role == Role::Tool {
                if let Some(name) = &m.tool_name {
                    out["tool_name"] = json!(name);
                }
                if let Some(id) = &m.tool_call_id {
                    out["tool_call_id"] = json!(id);
                }
            }
            out
        })
        .collect()
}

/// One entry of `message.tool_calls`. Arguments normally arrive as an object; a string of JSON is
/// accepted too, since some model templates produce one.
pub(crate) fn parse_tool_call(value: &Value, ordinal: usize) -> Option<ToolCall> {
    let function = value.get("function")?;
    let name = function.get("name")?.as_str()?.to_string();
    let arguments = match function.get("arguments") {
        Some(Value::String(text)) => serde_json::from_str(text).unwrap_or(Value::String(text.clone())),
        Some(other) => other.clone(),
        None => json!({}),
    };
    let id = value
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("call_{}_{}", ordinal, uuid::Uuid::new_v4().simple()));
    Some(ToolCall { id, name, arguments })
}

#[async_trait]
impl Provider for Ollama {
    fn kind(&self) -> &'static str {
        "ollama"
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    async fn health(&self) -> Result<String> {
        let value = self.get_json("/api/version").await?;
        Ok(value.get("version").and_then(Value::as_str).unwrap_or("unknown").to_string())
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        let value = self.get_json("/api/tags").await?;
        let models = value.get("models").and_then(Value::as_array).cloned().unwrap_or_default();
        Ok(models
            .iter()
            .map(|m| {
                let details = m.get("details").cloned().unwrap_or(Value::Null);
                let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
                ModelInfo {
                    name: text(m, "name").or_else(|| text(m, "model")).unwrap_or_default(),
                    provider: self.name.clone(),
                    size_bytes: m.get("size").and_then(Value::as_u64),
                    family: text(&details, "family"),
                    parameter_size: text(&details, "parameter_size"),
                    quantization: text(&details, "quantization_level"),
                    modified_at: text(m, "modified_at"),
                    digest: text(m, "digest"),
                }
            })
            .filter(|m| !m.name.is_empty())
            .collect())
    }

    async fn show(&self, model: &str) -> Result<ModelDetails> {
        let value = self.post_json("/api/show", &json!({ "model": model })).await?;
        let capabilities: Vec<String> = value
            .get("capabilities")
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(|c| c.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        // `model_info` holds GGUF metadata; the context key is `<architecture>.context_length`.
        let max_context = value.get("model_info").and_then(Value::as_object).and_then(|info| {
            info.iter().find(|(key, _)| key.ends_with(".context_length")).and_then(|(_, v)| v.as_u64())
        });
        // `thinking.values` lists the allowed settings; `false` among several means it can be switched off.
        let thinking_values = value.get("thinking").and_then(|t| t.get("values")).and_then(Value::as_array);
        let thinking_optional = match thinking_values {
            Some(values) => values.iter().any(|v| v == &Value::Bool(false)) && values.len() > 1,
            None => capabilities.iter().any(|c| c == "thinking"),
        };
        let details = value.get("details").cloned().unwrap_or(Value::Null);
        let text = |key: &str| details.get(key).and_then(Value::as_str).map(str::to_string);
        let license = value
            .get("license")
            .and_then(Value::as_str)
            .map(|l| l.lines().find(|line| !line.trim().is_empty()).unwrap_or("").trim().to_string())
            .filter(|l| !l.is_empty());
        Ok(ModelDetails {
            name: model.to_string(),
            capabilities,
            max_context,
            thinking_optional,
            license,
            parameter_size: text("parameter_size"),
            quantization: text("quantization_level"),
            family: text("family"),
        })
    }

    async fn loaded(&self) -> Result<Vec<LoadedModel>> {
        let value = self.get_json("/api/ps").await?;
        let models = value.get("models").and_then(Value::as_array).cloned().unwrap_or_default();
        Ok(models
            .iter()
            .map(|m| LoadedModel {
                name: m.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
                provider: self.name.clone(),
                size_bytes: m.get("size").and_then(Value::as_u64).unwrap_or(0),
                size_vram_bytes: m.get("size_vram").and_then(Value::as_u64).unwrap_or(0),
                context_length: m.get("context_length").and_then(Value::as_u64),
                expires_at: m.get("expires_at").and_then(Value::as_str).map(str::to_string),
            })
            .collect())
    }

    async fn unload(&self, model: &str) -> Result<()> {
        self.post_json("/api/generate", &json!({ "model": model, "keep_alive": 0, "stream": false })).await?;
        Ok(())
    }

    async fn chat(
        &self,
        request: ChatRequest,
        events: mpsc::Sender<ChatEvent>,
        cancel: CancellationToken,
    ) -> Result<ChatStats> {
        let mut options = serde_json::Map::new();
        if let Some(num_ctx) = request.num_ctx {
            options.insert("num_ctx".into(), json!(num_ctx));
        }
        if let Some(temperature) = request.temperature {
            options.insert("temperature".into(), json!(temperature));
        }
        if let Some(seed) = request.seed {
            options.insert("seed".into(), json!(seed));
        }
        if let Some(max_tokens) = request.max_tokens {
            options.insert("num_predict".into(), json!(max_tokens));
        }
        let mut body = json!({
            "model": request.model,
            "messages": to_wire(&request.messages),
            "stream": true,
            "options": Value::Object(options),
        });
        if !request.tools.is_empty() {
            body["tools"] = Value::Array(
                request
                    .tools
                    .iter()
                    .map(|t| {
                        json!({
                            "type": "function",
                            "function": { "name": t.name, "description": t.description, "parameters": t.parameters }
                        })
                    })
                    .collect(),
            );
        }
        if let Some(think) = request.think {
            body["think"] = json!(think);
        }
        if let Some(keep_alive) = &request.keep_alive {
            body["keep_alive"] = json!(keep_alive);
        }

        let started = Instant::now();
        let mut stats = ChatStats::default();
        let mut finished = false;
        let mut calls = 0usize;
        let mut reader = self.open_stream("/api/chat", &body, &cancel).await?;
        while let Some(chunk) = reader.next(&cancel).await? {
            let mut batch: Vec<ChatEvent> = Vec::new();
            if let Some(message) = chunk.get("message") {
                if let Some(thinking) =
                    message.get("thinking").and_then(Value::as_str).filter(|t| !t.is_empty())
                {
                    batch.push(ChatEvent::Thinking(thinking.to_string()));
                }
                if let Some(content) =
                    message.get("content").and_then(Value::as_str).filter(|t| !t.is_empty())
                {
                    batch.push(ChatEvent::Content(content.to_string()));
                }
                if let Some(list) = message.get("tool_calls").and_then(Value::as_array) {
                    for entry in list {
                        if let Some(call) = parse_tool_call(entry, calls) {
                            calls += 1;
                            batch.push(ChatEvent::ToolCall(call));
                        }
                    }
                }
            }
            if !batch.is_empty() {
                stats.ttft_ms.get_or_insert(started.elapsed().as_secs_f64() * 1000.0);
            }
            for event in batch {
                tokio::select! {
                    _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
                    sent = events.send(event) => {
                        if sent.is_err() {
                            return Err(ProviderError::Cancelled);
                        }
                    }
                }
            }
            if chunk.get("done").and_then(Value::as_bool) == Some(true) {
                finished = true;
                stats.prompt_tokens = chunk.get("prompt_eval_count").and_then(Value::as_u64);
                stats.completion_tokens = chunk.get("eval_count").and_then(Value::as_u64);
                stats.load_ms = nanos_to_ms(&chunk, "load_duration");
                stats.prompt_eval_ms = nanos_to_ms(&chunk, "prompt_eval_duration");
                stats.eval_ms = nanos_to_ms(&chunk, "eval_duration");
                stats.total_ms = nanos_to_ms(&chunk, "total_duration");
                stats.done_reason = chunk.get("done_reason").and_then(Value::as_str).map(str::to_string);
                break;
            }
        }
        if !finished {
            // "A stream that ends without `done: true` is incomplete, even with HTTP 200."
            return Err(ProviderError::Incomplete);
        }
        if calls > 0 && stats.done_reason.as_deref() == Some("stop") {
            stats.done_reason = Some("tool_calls".into());
        }
        Ok(stats)
    }

    async fn pull(
        &self,
        model: &str,
        progress: mpsc::Sender<PullProgress>,
        cancel: CancellationToken,
    ) -> Result<()> {
        let mut succeeded = false;
        let mut reader =
            self.open_stream("/api/pull", &json!({ "model": model, "stream": true }), &cancel).await?;
        while let Some(line) = reader.next(&cancel).await? {
            let status = line.get("status").and_then(Value::as_str).unwrap_or_default().to_string();
            if status == "success" {
                succeeded = true;
            }
            let _ = progress
                .send(PullProgress {
                    status,
                    digest: line.get("digest").and_then(Value::as_str).map(str::to_string),
                    total: line.get("total").and_then(Value::as_u64),
                    completed: line.get("completed").and_then(Value::as_u64),
                })
                .await;
        }
        if succeeded { Ok(()) } else { Err(self.api_error(format!("pull of {model} ended without success"))) }
    }

    async fn delete(&self, model: &str) -> Result<()> {
        let url = self.url("/api/delete");
        let response = self
            .client
            .delete(&url)
            .json(&json!({ "model": model }))
            .send()
            .await
            .map_err(|e| unreachable(&self.name, &url, &e))?;
        self.read_json(response).await.map(|_| ())
    }

    /// GGUF import in the current API: upload the file as a blob named by its SHA-256, then
    /// create a model whose `files` map points at it. Ollama does not quantize on import.
    async fn import_gguf(&self, name: &str, path: &Path, system: Option<&str>) -> Result<()> {
        let owned = path.to_path_buf();
        let digest = tokio::task::spawn_blocking(move || sha256_file(&owned))
            .await
            .map_err(|e| ProviderError::Other(e.to_string()))?
            .map_err(|e| ProviderError::Other(format!("could not read {}: {e}", path.display())))?;
        let blob_url = self.url(&format!("/api/blobs/sha256:{digest}"));
        let head =
            self.client.head(&blob_url).send().await.map_err(|e| unreachable(&self.name, &blob_url, &e))?;
        if !head.status().is_success() {
            let file = tokio::fs::File::open(path)
                .await
                .map_err(|e| ProviderError::Other(format!("could not open {}: {e}", path.display())))?;
            let length = file.metadata().await.map(|m| m.len()).unwrap_or(0);
            let stream = tokio_util::io::ReaderStream::with_capacity(file, 1 << 20);
            let response = self
                .client
                .post(&blob_url)
                .header(reqwest::header::CONTENT_LENGTH, length)
                .body(reqwest::Body::wrap_stream(stream))
                .send()
                .await
                .map_err(|e| unreachable(&self.name, &blob_url, &e))?;
            if !response.status().is_success() {
                let status = response.status().as_u16();
                let text = response.text().await.unwrap_or_default();
                return Err(self.api_error(format!("blob upload failed: {}", error_text(&text, status))));
            }
        }
        let file_name =
            path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "model.gguf".into());
        let mut files = serde_json::Map::new();
        files.insert(file_name, json!(format!("sha256:{digest}")));
        let mut body = json!({ "model": name, "files": Value::Object(files), "stream": true });
        if let Some(system) = system {
            body["system"] = json!(system);
        }
        let never = CancellationToken::new();
        let mut succeeded = false;
        let mut reader = self.open_stream("/api/create", &body, &never).await?;
        while let Some(line) = reader.next(&never).await? {
            if line.get("status").and_then(Value::as_str) == Some("success") {
                succeeded = true;
            }
        }
        if succeeded { Ok(()) } else { Err(self.api_error(format!("creating {name} ended without success"))) }
    }
}

/// SHA-256 of a file as lowercase hex, read in 1 MiB pieces.
fn sha256_file(path: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_calls_parse_from_object_and_string_arguments() {
        let object = json!({"function": {"index": 0, "name": "read_file", "arguments": {"path": "a.txt"}}});
        let call = parse_tool_call(&object, 0).unwrap();
        assert_eq!(call.name, "read_file");
        assert_eq!(call.arguments["path"], "a.txt");
        assert!(call.id.starts_with("call_0_"));

        let string = json!({"id": "abc", "function": {"name": "x", "arguments": "{\"n\": 2}"}});
        let call = parse_tool_call(&string, 1).unwrap();
        assert_eq!(call.id, "abc");
        assert_eq!(call.arguments["n"], 2);

        assert!(parse_tool_call(&json!({"function": {}}), 0).is_none());
    }

    #[test]
    fn wire_messages_carry_tool_calls_and_results() {
        let call = ToolCall { id: "c1".into(), name: "list_dir".into(), arguments: json!({"path": "."}) };
        let mut assistant = ChatMessage::text(Role::Assistant, "");
        assistant.thinking = Some("let me look".into());
        assistant.tool_calls.push(call.clone());
        let wire = to_wire(&[
            ChatMessage::text(Role::User, "hi"),
            assistant,
            ChatMessage::tool_result(&call, "a.txt"),
        ]);
        assert_eq!(wire[0], json!({"role": "user", "content": "hi"}));
        assert_eq!(wire[1]["thinking"], "let me look");
        assert_eq!(wire[1]["tool_calls"][0]["function"]["arguments"]["path"], ".");
        assert_eq!(wire[2]["role"], "tool");
        assert_eq!(wire[2]["tool_name"], "list_dir");
        assert_eq!(wire[2]["content"], "a.txt");
    }

    #[test]
    fn error_bodies_are_unwrapped() {
        assert_eq!(error_text("{\"error\":\"model not found\"}", 404), "model not found");
        assert_eq!(error_text("oops", 500), "HTTP 500: oops");
    }

    #[test]
    fn sha256_matches_a_known_value() {
        let path = std::env::temp_dir().join(format!("saraswati-sha-{}", uuid::Uuid::new_v4()));
        std::fs::write(&path, b"abc").unwrap();
        let digest = sha256_file(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(digest, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
