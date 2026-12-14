//! OpenAI-compatible adapter: llama.cpp's `llama-server`, LM Studio, TabbyAPI, or any URL that
//! serves `/v1/chat/completions` and `/v1/models`.
//!
//! Differences from Ollama's native API that this adapter absorbs: server-sent events instead of
//! NDJSON, tool-call arguments as a string of JSON delivered in fragments, tool results keyed by
//! `tool_call_id`, and thinking in `reasoning_content` (llama-server) or `reasoning`.

use std::collections::BTreeMap;
use std::time::Instant;

use async_trait::async_trait;
use futures_util::StreamExt;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::{
    ChatEvent, ChatMessage, ChatRequest, ChatStats, LoadedModel, ModelDetails, ModelInfo, Provider,
    ProviderError, Result, Role, ToolCall, http_client, unreachable,
};

pub struct OpenAiCompatible {
    name: String,
    kind: &'static str,
    base_url: String,
    api_key: Option<String>,
    client: reqwest::Client,
}

impl OpenAiCompatible {
    /// `base_url` is the server root (`http://127.0.0.1:8181`), with or without a trailing `/v1`.
    pub fn new(name: impl Into<String>, base_url: impl Into<String>, api_key: Option<String>) -> Self {
        let base = base_url.into();
        let base = base.trim_end_matches('/').trim_end_matches("/v1").to_string();
        Self { name: name.into(), kind: "openai", base_url: base, api_key, client: http_client() }
    }

    /// The same adapter, labelled as llama.cpp (it also reads llama-server's `timings`).
    pub fn llamacpp(name: impl Into<String>, base_url: impl Into<String>) -> Self {
        let mut provider = Self::new(name, base_url, None);
        provider.kind = "llamacpp";
        provider
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        let builder = self.client.request(method, self.url(path));
        match &self.api_key {
            Some(key) if !key.is_empty() => builder.bearer_auth(key),
            _ => builder,
        }
    }

    fn api_error(&self, message: impl Into<String>) -> ProviderError {
        ProviderError::Api { provider: self.name.clone(), message: message.into() }
    }
}

fn error_text(body: &str, status: u16) -> String {
    let parsed = serde_json::from_str::<Value>(body).ok();
    let message = parsed.as_ref().and_then(|v| {
        v.get("error")
            .and_then(|e| e.get("message").and_then(Value::as_str).or_else(|| e.as_str()))
            .map(str::to_string)
    });
    message.unwrap_or_else(|| format!("HTTP {status}: {}", body.trim()))
}

/// Hearth's messages in the OpenAI shape.
pub(crate) fn to_wire(messages: &[ChatMessage]) -> Vec<Value> {
    messages
        .iter()
        .map(|m| match m.role {
            Role::Tool => json!({
                "role": "tool",
                "tool_call_id": m.tool_call_id.clone().unwrap_or_default(),
                "content": m.content,
            }),
            Role::User if !m.images.is_empty() => {
                let mut parts = vec![json!({ "type": "text", "text": m.content })];
                for image in &m.images {
                    let url = if image.starts_with("data:") {
                        image.clone()
                    } else {
                        format!("data:image/png;base64,{image}")
                    };
                    parts.push(json!({ "type": "image_url", "image_url": { "url": url } }));
                }
                json!({ "role": "user", "content": parts })
            }
            _ => {
                let mut out = json!({ "role": m.role.as_str(), "content": m.content });
                if !m.tool_calls.is_empty() {
                    out["tool_calls"] = Value::Array(
                        m.tool_calls
                            .iter()
                            .map(|call| {
                                json!({
                                    "id": call.id,
                                    "type": "function",
                                    "function": { "name": call.name, "arguments": call.arguments.to_string() }
                                })
                            })
                            .collect(),
                    );
                }
                out
            }
        })
        .collect()
}

/// Tool calls arrive as fragments keyed by `index`; this joins them.
#[derive(Default)]
pub(crate) struct ToolCallAssembler {
    partial: BTreeMap<u64, (String, String, String)>,
}

impl ToolCallAssembler {
    pub(crate) fn push(&mut self, delta: &Value) {
        let Some(list) = delta.as_array() else { return };
        for entry in list {
            let index = entry.get("index").and_then(Value::as_u64).unwrap_or(self.partial.len() as u64);
            let slot = self.partial.entry(index).or_default();
            if let Some(id) = entry.get("id").and_then(Value::as_str) {
                if !id.is_empty() {
                    slot.0 = id.to_string();
                }
            }
            if let Some(function) = entry.get("function") {
                if let Some(name) = function.get("name").and_then(Value::as_str) {
                    slot.1.push_str(name);
                }
                match function.get("arguments") {
                    Some(Value::String(fragment)) => slot.2.push_str(fragment),
                    Some(Value::Null) | None => {}
                    // Some servers send the finished object in one piece.
                    Some(object) => slot.2 = object.to_string(),
                }
            }
        }
    }

    pub(crate) fn finish(self) -> Vec<ToolCall> {
        self.partial
            .into_iter()
            .filter(|(_, (_, name, _))| !name.is_empty())
            .map(|(index, (id, name, arguments))| {
                let arguments = if arguments.trim().is_empty() {
                    json!({})
                } else {
                    serde_json::from_str(&arguments).unwrap_or(Value::String(arguments))
                };
                let id = if id.is_empty() {
                    format!("call_{index}_{}", uuid::Uuid::new_v4().simple())
                } else {
                    id
                };
                ToolCall { id, name, arguments }
            })
            .collect()
    }
}

#[async_trait]
impl Provider for OpenAiCompatible {
    fn kind(&self) -> &'static str {
        self.kind
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    async fn health(&self) -> Result<String> {
        let url = self.url("/v1/models");
        let response = self
            .request(reqwest::Method::GET, "/v1/models")
            .send()
            .await
            .map_err(|e| unreachable(&self.name, &url, &e))?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let text = response.text().await.unwrap_or_default();
            return Err(self.api_error(error_text(&text, status)));
        }
        Ok(format!("{} (OpenAI-compatible)", self.kind))
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        let url = self.url("/v1/models");
        let response = self
            .request(reqwest::Method::GET, "/v1/models")
            .send()
            .await
            .map_err(|e| unreachable(&self.name, &url, &e))?;
        let status = response.status().as_u16();
        let text = response.text().await.map_err(|e| self.api_error(e.to_string()))?;
        if !(200..300).contains(&status) {
            return Err(self.api_error(error_text(&text, status)));
        }
        let value: Value = serde_json::from_str(&text)
            .map_err(|e| ProviderError::Protocol { provider: self.name.clone(), detail: e.to_string() })?;
        let list = value.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
        Ok(list
            .iter()
            .filter_map(|m| m.get("id").and_then(Value::as_str))
            .map(|id| ModelInfo { name: id.to_string(), provider: self.name.clone(), ..Default::default() })
            .collect())
    }

    async fn show(&self, model: &str) -> Result<ModelDetails> {
        // The OpenAI API has no capability listing. Tools are assumed; the benchmark is what proves them.
        Ok(ModelDetails {
            name: model.to_string(),
            capabilities: vec!["completion".into(), "tools".into()],
            thinking_optional: true,
            ..Default::default()
        })
    }

    async fn loaded(&self) -> Result<Vec<LoadedModel>> {
        // A plain OpenAI-compatible server keeps its one model loaded; sizes are not reported.
        Ok(Vec::new())
    }

    async fn unload(&self, _model: &str) -> Result<()> {
        Err(ProviderError::Unsupported {
            provider: self.name.clone(),
            what: "unloading through the API".into(),
        })
    }

    async fn chat(
        &self,
        request: ChatRequest,
        events: mpsc::Sender<ChatEvent>,
        cancel: CancellationToken,
    ) -> Result<ChatStats> {
        let mut body = json!({
            "model": request.model,
            "messages": to_wire(&request.messages),
            "stream": true,
            "stream_options": { "include_usage": true },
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
        if let Some(temperature) = request.temperature {
            body["temperature"] = json!(temperature);
        }
        if let Some(seed) = request.seed {
            body["seed"] = json!(seed);
        }
        if let Some(max_tokens) = request.max_tokens {
            body["max_tokens"] = json!(max_tokens);
        }
        if let Some(think) = request.think {
            // llama-server reads the chat template's switch from here; other servers ignore it.
            body["chat_template_kwargs"] = json!({ "enable_thinking": think });
        }

        let url = self.url("/v1/chat/completions");
        let started = Instant::now();
        let send = self.request(reqwest::Method::POST, "/v1/chat/completions").json(&body).send();
        let response = tokio::select! {
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
            response = send => response.map_err(|e| unreachable(&self.name, &url, &e))?,
        };
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let text = response.text().await.unwrap_or_default();
            return Err(self.api_error(error_text(&text, status)));
        }

        let mut stats = ChatStats::default();
        let mut assembler = ToolCallAssembler::default();
        let mut stream = response.bytes_stream();
        let mut buffer: Vec<u8> = Vec::new();
        let mut finished = false;
        'outer: loop {
            let chunk = tokio::select! {
                _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
                chunk = stream.next() => chunk,
            };
            let Some(chunk) = chunk else { break };
            let chunk = chunk.map_err(|e| self.api_error(format!("stream broke: {e}")))?;
            buffer.extend_from_slice(&chunk);
            while let Some(newline) = buffer.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = buffer.drain(..=newline).collect();
                let line = String::from_utf8_lossy(&line);
                let Some(data) = line.trim().strip_prefix("data:") else { continue };
                let data = data.trim();
                if data == "[DONE]" {
                    finished = true;
                    break 'outer;
                }
                let Ok(value) = serde_json::from_str::<Value>(data) else { continue };
                if let Some(error) = value.get("error") {
                    let message = error.get("message").and_then(Value::as_str).unwrap_or("unknown error");
                    return Err(self.api_error(message));
                }
                if let Some(usage) = value.get("usage").filter(|u| u.is_object()) {
                    stats.prompt_tokens =
                        usage.get("prompt_tokens").and_then(Value::as_u64).or(stats.prompt_tokens);
                    stats.completion_tokens =
                        usage.get("completion_tokens").and_then(Value::as_u64).or(stats.completion_tokens);
                }
                // llama-server adds measured timings to the last chunk.
                if let Some(timings) = value.get("timings").filter(|t| t.is_object()) {
                    stats.prompt_eval_ms = timings.get("prompt_ms").and_then(Value::as_f64);
                    stats.eval_ms = timings.get("predicted_ms").and_then(Value::as_f64);
                    stats.prompt_tokens =
                        timings.get("prompt_n").and_then(Value::as_u64).or(stats.prompt_tokens);
                    stats.completion_tokens =
                        timings.get("predicted_n").and_then(Value::as_u64).or(stats.completion_tokens);
                }
                let Some(choice) = value.get("choices").and_then(|c| c.get(0)) else { continue };
                if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
                    stats.done_reason = Some(reason.to_string());
                }
                let Some(delta) = choice.get("delta") else { continue };
                let mut batch: Vec<ChatEvent> = Vec::new();
                let thinking = delta
                    .get("reasoning_content")
                    .or_else(|| delta.get("reasoning"))
                    .and_then(Value::as_str)
                    .filter(|t| !t.is_empty());
                if let Some(thinking) = thinking {
                    batch.push(ChatEvent::Thinking(thinking.to_string()));
                }
                if let Some(content) = delta.get("content").and_then(Value::as_str).filter(|t| !t.is_empty())
                {
                    batch.push(ChatEvent::Content(content.to_string()));
                }
                if let Some(calls) = delta.get("tool_calls") {
                    assembler.push(calls);
                    stats.ttft_ms.get_or_insert(started.elapsed().as_secs_f64() * 1000.0);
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
            }
        }
        if !finished && stats.done_reason.is_none() {
            return Err(ProviderError::Incomplete);
        }
        for call in assembler.finish() {
            if events.send(ChatEvent::ToolCall(call)).await.is_err() {
                return Err(ProviderError::Cancelled);
            }
        }
        stats.total_ms = Some(started.elapsed().as_secs_f64() * 1000.0);
        Ok(stats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fragments_join_into_calls() {
        let mut assembler = ToolCallAssembler::default();
        assembler
            .push(&json!([{"index": 0, "id": "call_a", "function": {"name": "read_file", "arguments": ""}}]));
        assembler.push(&json!([{"index": 0, "function": {"arguments": "{\"pa"}}]));
        assembler.push(&json!([{"index": 0, "function": {"arguments": "th\": \"a.txt\"}"}}]));
        assembler.push(
            &json!([{"index": 1, "id": "call_b", "function": {"name": "list_dir", "arguments": "{}"}}]),
        );
        let calls = assembler.finish();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].id, "call_a");
        assert_eq!(calls[0].arguments["path"], "a.txt");
        assert_eq!(calls[1].name, "list_dir");
        assert_eq!(calls[1].arguments, json!({}));
    }

    #[test]
    fn unparseable_arguments_are_kept_as_text_for_the_repair_step() {
        let mut assembler = ToolCallAssembler::default();
        assembler.push(&json!([{"index": 0, "function": {"name": "x", "arguments": "{not json"}}]));
        let calls = assembler.finish();
        assert_eq!(calls[0].arguments, Value::String("{not json".into()));
    }

    #[test]
    fn wire_format_uses_string_arguments_and_call_ids() {
        let call = ToolCall { id: "c1".into(), name: "list_dir".into(), arguments: json!({"path": "."}) };
        let mut assistant = ChatMessage::text(Role::Assistant, "");
        assistant.tool_calls.push(call.clone());
        let mut user = ChatMessage::text(Role::User, "what is this?");
        user.images.push("AAAA".into());
        let wire = to_wire(&[user, assistant, ChatMessage::tool_result(&call, "a.txt")]);
        assert_eq!(wire[0]["content"][1]["image_url"]["url"], "data:image/png;base64,AAAA");
        assert_eq!(wire[1]["tool_calls"][0]["function"]["arguments"], "{\"path\":\".\"}");
        assert_eq!(wire[2], json!({"role": "tool", "tool_call_id": "c1", "content": "a.txt"}));
    }

    #[test]
    fn base_url_accepts_a_v1_suffix() {
        let provider = OpenAiCompatible::new("x", "http://127.0.0.1:8181/v1/", None);
        assert_eq!(provider.url("/v1/models"), "http://127.0.0.1:8181/v1/models");
    }
}
