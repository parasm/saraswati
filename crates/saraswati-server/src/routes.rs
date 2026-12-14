//! The HTTP API. JSON in and out; long-running operations stream server-sent events.

use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use futures_util::Stream;
use saraswati_core::agent::{AgentEvent, ApprovalMode, TurnOptions, UserInput, run_turn};
use saraswati_core::app::{AppError, ApprovalDecision, Saraswati};
use saraswati_core::catalog;
use saraswati_core::mcp::McpConfig;
use saraswati_core::permissions::Tier;
use saraswati_core::providers::PullProgress;
use saraswati_core::runtime::{LlamaServerSpec, OllamaRuntime};
use saraswati_core::settings::{Preset, UiSettings};
use saraswati_core::store::{ModelSettings, StoreError};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::ReceiverStream;
use tokio_util::sync::CancellationToken;

use crate::ServerState;

pub(crate) type AppState = Arc<ServerState>;

pub struct ApiError(StatusCode, String);

impl ApiError {
    pub(crate) fn bad(message: impl Into<String>) -> Self {
        Self(StatusCode::BAD_REQUEST, message.into())
    }
    pub(crate) fn not_found(message: impl Into<String>) -> Self {
        Self(StatusCode::NOT_FOUND, message.into())
    }
    pub(crate) fn internal(message: impl ToString) -> Self {
        Self(StatusCode::INTERNAL_SERVER_ERROR, message.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

impl From<StoreError> for ApiError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::NotFound(what) => Self::not_found(format!("not found: {what}")),
            other => Self::internal(other),
        }
    }
}

impl From<AppError> for ApiError {
    fn from(error: AppError) -> Self {
        match error {
            AppError::Store(store) => store.into(),
            AppError::Provider(provider) => Self(StatusCode::BAD_GATEWAY, provider.to_string()),
            AppError::Other(message) => Self::bad(message),
        }
    }
}

pub(crate) type ApiResult<T> = Result<T, ApiError>;

/// What the Lab recorded about a model it made, in the form the Models screen shows.
fn lab_summary(lab: &Value) -> Value {
    let kind = lab["kind"].as_str().unwrap_or("fine-tuned");
    let job_kind = if kind == "modified" { "heretic" } else { "finetune" };
    json!({
        "kind": kind,
        "base": lab["base"],
        "licence": lab["licence"],
        "method": lab["method"],
        "preset": lab["preset_title"],
        "job": lab["job"],
        "adapter": lab["adapter"],
        "summary": saraswati_core::lab::summarize_result(job_kind, &lab["result"]),
    })
}

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/status", get(status))
        .route("/machine", get(machine))
        .route("/machine/live", get(machine_live))
        .route("/machine/unload-all", post(unload_all))
        .route("/models", get(models))
        .route("/models/default", post(set_default_model))
        .route("/models/pull", post(pull_model))
        .route("/models/import", post(import_model))
        .route("/models/bench", post(bench_model))
        .route("/models/settings", put(set_model_settings))
        .route("/models/remove", post(remove_model))
        .route("/benchmarks", get(benchmarks))
        .route("/conversations", get(list_conversations).post(create_conversation))
        .route(
            "/conversations/{id}",
            get(get_conversation).patch(update_conversation).delete(delete_conversation),
        )
        .route("/conversations/{id}/turn", post(turn))
        .route("/conversations/{id}/stop", post(stop_turn))
        .route("/approvals", get(pending_approvals))
        .route("/approvals/{call_id}", post(approve))
        .route("/tools", get(tools))
        .route("/policy", put(set_policy))
        .route("/policy/always-allow", post(always_allow))
        .route("/audit", get(audit))
        .route("/mcp", get(mcp_status).put(set_mcp))
        .route("/mcp/reload", post(mcp_reload))
        .route("/settings", get(get_settings).put(set_settings))
        .route("/remote/link", get(remote_link))
        .route("/hf/search", get(hf_search))
        .route("/hf/files", get(hf_files))
        .route("/hf/pull", post(hf_pull))
        .route("/hf/token", get(hf_token_status).put(hf_token_set).delete(hf_token_clear))
        .merge(crate::lab_routes::routes())
        .merge(crate::studio_routes::routes())
        .merge(crate::comfy_routes::routes())
        .route_layer(middleware::from_fn_with_state(state.clone(), require_token));
    let app = Router::new().route("/api/health", get(health)).nest("/api", api);
    let app = match &state.web_dir {
        Some(dir) => {
            let index = dir.join("index.html");
            let files = tower_http::services::ServeDir::new(dir)
                .fallback(tower_http::services::ServeFile::new(index));
            app.fallback_service(files)
        }
        None => app.fallback(no_ui),
    };
    app.layer(middleware::from_fn_with_state(state.clone(), guard_host)).with_state(state)
}

// --- middleware -------------------------------------------------------------------------------

/// Refuses requests addressed to a host name this server does not listen on (DNS rebinding),
/// and adds the response headers that keep the page self-contained.
async fn guard_host(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let host =
        request.headers().get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or_default().to_lowercase();
    if !state.allowed_hosts.contains(&host) {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": "this address is not served" })))
            .into_response();
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    headers.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    headers.insert("x-frame-options", HeaderValue::from_static("DENY"));
    headers.insert(
        "content-security-policy",
        HeaderValue::from_static(
            "default-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; style-src 'self' 'unsafe-inline'; \
             script-src 'self'; connect-src 'self'; font-src 'self' data:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'",
        ),
    );
    response
}

fn same(a: &str, b: &str) -> bool {
    // Compare every byte so timing does not reveal how much of a guess was right.
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

async fn require_token(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let given = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .unwrap_or_default();
    if !same(given, &state.token) {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "missing or wrong token" })))
            .into_response();
    }
    next.run(request).await
}

async fn health() -> Json<Value> {
    Json(json!({ "ok": true, "name": "saraswati", "version": saraswati_core::VERSION }))
}

async fn no_ui() -> Html<&'static str> {
    Html(
        "<!doctype html><meta charset=utf-8><title>Saraswati</title><body style=\"font:16px system-ui;background:#16130f;color:#e8e0d4;padding:3rem\">\
         <h1>Saraswati is running</h1><p>The web UI has not been built yet. In the project folder run <code>npm install</code> and \
         <code>npm run build</code> inside <code>web/</code>, then restart <code>saraswati serve</code>.</p><p>The API is available under <code>/api</code>.</p>",
    )
}

// --- status and machine -----------------------------------------------------------------------

async fn loaded_models(app: &Saraswati) -> Vec<Value> {
    let mut all = Vec::new();
    for provider in app.providers().unwrap_or_default() {
        if let Ok(models) = provider.loaded().await {
            for model in models {
                let mut row = serde_json::to_value(&model).unwrap_or_default();
                row["gpu_percent"] = json!(model.gpu_percent());
                all.push(row);
            }
        }
    }
    // A llama-server model: the server only reports its name, so sizes come from Saraswati's own record.
    if saraswati_core::runtime::managed_pid("llamacpp", "llama-server").is_some()
        && let Ok(provider) = app.provider("llamacpp")
    {
        for model in provider.list_models().await.unwrap_or_default() {
            let saved = app.store.get_model(&model.name).ok().flatten();
            let size = saved
                .as_ref()
                .and_then(|s| s.notes.as_ref())
                .and_then(|n| n["size_bytes"].as_u64())
                .unwrap_or(0);
            all.push(json!({
                    "name": model.name, "provider": "llamacpp", "size_bytes": size, "size_vram_bytes": null,
                    "context_length": saved.as_ref().and_then(|s| s.num_ctx), "expires_at": null, "gpu_percent": null,
                }));
        }
    }
    all
}

async fn status(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let app = &state.app;
    let mut providers = Vec::new();
    for config in app.settings.providers()? {
        // A llama-server that Saraswati starts on demand is simply not there most of the time;
        // asking it would only wait for the connection to fail.
        let idle_llama = config.kind == "llamacpp"
            && config.managed
            && saraswati_core::runtime::managed_pid("llamacpp", "llama-server").is_none();
        let health = if idle_llama {
            Err(saraswati_core::providers::ProviderError::Other(
                "not running (started when one of its models is used)".into(),
            ))
        } else {
            Saraswati::build_provider(&config).health().await
        };
        providers.push(json!({
            "name": config.name, "kind": config.kind, "url": config.url, "managed": config.managed,
            "reachable": health.is_ok(), "version": health.as_ref().ok(), "error": health.err().map(|e| e.to_string()),
        }));
    }
    Ok(Json(json!({
        "version": saraswati_core::VERSION,
        "providers": providers,
        "default_model": app.settings.default_model()?,
        "budget": app.budget().await,
        "loaded": loaded_models(app).await,
        "ui": app.settings.ui()?,
    })))
}

async fn machine(State(_state): State<AppState>) -> ApiResult<Json<Value>> {
    let models_dir = OllamaModelsDir::get();
    let report = tokio::task::spawn_blocking(move || {
        saraswati_core::probe::probe(&saraswati_core::probe::ProbeOptions { models_dir: Some(models_dir) })
    })
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(serde_json::to_value(report).map_err(ApiError::internal)?))
}

struct OllamaModelsDir;

impl OllamaModelsDir {
    fn get() -> PathBuf {
        std::env::var_os("OLLAMA_MODELS")
            .map(PathBuf::from)
            .unwrap_or_else(|| saraswati_core::paths::home_dir().join(".ollama"))
    }
}

async fn machine_live(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let snapshot = tokio::task::spawn_blocking(|| {
        let (gpus, processes) = saraswati_core::probe::gpu_snapshot();
        let mut system = sysinfo::System::new();
        system.refresh_memory();
        system.refresh_cpu_usage();
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        system.refresh_cpu_usage();
        (gpus, processes, system.total_memory(), system.available_memory(), system.global_cpu_usage())
    })
    .await
    .map_err(ApiError::internal)?;
    let (gpus, processes, ram_total, ram_available, cpu) = snapshot;
    Ok(Json(json!({
        "gpus": gpus,
        "gpu_processes": processes,
        "ram": { "total_bytes": ram_total, "available_bytes": ram_available },
        "cpu_percent": cpu,
        "loaded": loaded_models(&state.app).await,
        "budget": state.app.budget().await,
    })))
}

async fn unload_all(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "unloaded": state.app.unload_all().await })))
}

// --- models -----------------------------------------------------------------------------------

async fn models(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let app = &state.app;
    let budget = app.budget().await;
    let default = app.settings.default_model()?;
    let loaded = loaded_models(app).await;
    let benchmarks = app.store.list_benchmarks(None)?;
    let catalog = catalog::recommended();
    let mut saved_all = app.store.list_models()?;
    let mut installed: Vec<Value> = Vec::new();
    let mut names: Vec<String> = Vec::new();

    let mut reachable = false;
    for provider in app.providers()? {
        if provider.kind() == "llamacpp" {
            // Its models are Saraswati's own registrations, listed below.
            continue;
        }
        let Ok(list) = provider.list_models().await else { continue };
        if provider.kind() == "ollama" {
            reachable = true;
        }
        for info in list {
            // Capabilities are asked once per model and remembered.
            let mut saved = saved_all.iter().find(|s| s.name == info.name).cloned();
            let known =
                saved.as_ref().and_then(|s| s.notes.as_ref()).and_then(|n| n.get("capabilities")).cloned();
            let capabilities = match known {
                Some(value) => value,
                None => {
                    let details = provider.show(&info.name).await.ok();
                    let value = json!({
                        "list": details.as_ref().map(|d| d.capabilities.clone()).unwrap_or_default(),
                        "max_context": details.as_ref().and_then(|d| d.max_context),
                        "thinking_optional": details.as_ref().map(|d| d.thinking_optional).unwrap_or(false),
                        "license": details.as_ref().and_then(|d| d.license.clone()),
                    });
                    let mut record = saved.clone().unwrap_or(ModelSettings {
                        name: info.name.clone(),
                        provider: provider.name().to_string(),
                        num_ctx: Some(saraswati_core::app::FALLBACK_NUM_CTX),
                        origin: Some("pulled".into()),
                        ..Default::default()
                    });
                    let mut notes = record.notes.take().unwrap_or_else(|| json!({}));
                    notes["capabilities"] = value.clone();
                    record.notes = Some(notes);
                    let _ = app.store.upsert_model(&record);
                    saved = Some(record);
                    value
                }
            };
            let ctx = saved.as_ref().and_then(|s| s.num_ctx).unwrap_or(saraswati_core::app::FALLBACK_NUM_CTX);
            let entry = catalog.iter().find(|e| e.name == info.name);
            let fit = match entry {
                Some(entry) => catalog::fit(
                    entry.file_gb,
                    entry.kv_gb_per_32k,
                    ctx,
                    entry.moe,
                    budget.vram_budget_gb,
                    budget.ram_available_gb,
                ),
                None => catalog::fit_unknown(
                    info.size_bytes.unwrap_or(0),
                    ctx,
                    budget.vram_budget_gb,
                    budget.ram_available_gb,
                ),
            };
            names.push(info.name.clone());
            installed.push(model_row(
                &info.name,
                provider.name(),
                info.size_bytes,
                info.parameter_size.clone(),
                info.quantization.clone(),
                info.family.clone(),
                saved.as_ref(),
                &capabilities,
                &fit,
                &default,
                &loaded,
                &benchmarks,
                entry,
            ));
        }
    }
    saved_all = app.store.list_models()?;
    for saved in saved_all.iter().filter(|s| s.provider == "llamacpp") {
        let size = saved.notes.as_ref().and_then(|n| n["size_bytes"].as_u64());
        let entry = catalog.iter().find(|e| e.name == saved.name);
        let ctx = saved.num_ctx.unwrap_or(saraswati_core::app::FALLBACK_NUM_CTX);
        let fit = match entry {
            Some(entry) => catalog::fit(
                entry.file_gb,
                entry.kv_gb_per_32k,
                ctx,
                entry.moe,
                budget.vram_budget_gb,
                budget.ram_available_gb,
            ),
            None => {
                catalog::fit_unknown(size.unwrap_or(0), ctx, budget.vram_budget_gb, budget.ram_available_gb)
            }
        };
        // A model registered with a vision file reads pictures (llama-server is started with it).
        let sees = saved.notes.as_ref().is_some_and(|n| n["llama_server"]["mmproj"].is_string());
        let list: Vec<&str> =
            if sees { vec!["completion", "tools", "vision"] } else { vec!["completion", "tools"] };
        let capabilities = json!({ "list": list, "thinking_optional": true });
        names.push(saved.name.clone());
        installed.push(model_row(
            &saved.name,
            "llamacpp",
            size,
            None,
            entry.map(|e| e.quant.clone()),
            None,
            Some(saved),
            &capabilities,
            &fit,
            &default,
            &loaded,
            &benchmarks,
            entry,
        ));
    }
    let recommended: Vec<Value> = catalog
        .iter()
        .map(|entry| {
            json!({
                "entry": entry,
                "fit": entry.fit(budget.vram_budget_gb, budget.ram_available_gb),
                "installed": names.contains(&entry.name),
            })
        })
        .collect();
    Ok(Json(
        json!({ "installed": installed, "recommended": recommended, "budget": budget, "default_model": default, "runtime_reachable": reachable }),
    ))
}

#[allow(clippy::too_many_arguments)]
fn model_row(
    name: &str,
    provider: &str,
    size_bytes: Option<u64>,
    parameter_size: Option<String>,
    quantization: Option<String>,
    family: Option<String>,
    saved: Option<&ModelSettings>,
    capabilities: &Value,
    fit: &catalog::FitReport,
    default: &Option<String>,
    loaded: &[Value],
    benchmarks: &[saraswati_core::store::Benchmark],
    entry: Option<&catalog::CatalogEntry>,
) -> Value {
    let is_loaded = loaded.iter().find(|l| l["name"] == name);
    let speed = benchmarks.iter().find(|b| b.model == name && b.kind == "speed");
    let tools = benchmarks.iter().find(|b| b.model == name && b.kind == "tools");
    json!({
        "name": name,
        "provider": provider,
        "title": entry.map(|e| e.title.clone()),
        "size_bytes": size_bytes,
        "parameter_size": parameter_size,
        "quantization": quantization,
        "family": family,
        "num_ctx": saved.and_then(|s| s.num_ctx),
        "think": saved.and_then(|s| s.think),
        "role": saved.and_then(|s| s.role.clone()),
        "label": saved.and_then(|s| s.label.clone()).or_else(|| entry.and_then(|e| e.label.clone())),
        "origin": saved.and_then(|s| s.origin.clone()),
        // For a model the Lab made: its base, the base's licence, how it was made, and the
        // numbers reported for it (loss and habit rates, or Heretic's scores against the baseline).
        "lab": saved.and_then(|s| s.notes.as_ref()).and_then(|n| n.get("lab")).map(lab_summary),
        "capabilities": capabilities["list"],
        "max_context": capabilities["max_context"],
        "thinking_optional": capabilities["thinking_optional"],
        "license": capabilities
            .get("license")
            .cloned()
            .filter(|l| !l.is_null())
            .or_else(|| entry.map(|e| json!(e.license)))
            .or_else(|| saved.and_then(|s| s.notes.as_ref()).and_then(|n| n["lab"].get("licence")).cloned()),
        "vision": capabilities["list"].as_array().is_some_and(|l| l.iter().any(|c| c == "vision")),
        "tools": capabilities["list"].as_array().is_some_and(|l| l.iter().any(|c| c == "tools")),
        "caveat": entry.and_then(|e| e.caveat.clone()),
        "default": default.as_deref() == Some(name),
        "loaded": is_loaded.is_some(),
        "gpu_percent": is_loaded.map(|l| l["gpu_percent"].clone()),
        "fit": fit,
        "benchmark": {
            "tokens_per_sec": speed.and_then(|b| b.tokens_per_sec),
            "ttft_ms": speed.and_then(|b| b.ttft_ms),
            "load_ms": speed.and_then(|b| b.load_ms),
            "num_ctx": speed.and_then(|b| b.num_ctx),
            "peak_vram_mib": speed.and_then(|b| b.peak_vram_mib),
            "gpu_percent": speed.and_then(|b| b.gpu_percent),
            "tool_passed": tools.and_then(|b| b.tool_passed),
            "tool_total": tools.and_then(|b| b.tool_total),
            "when": speed.map(|b| b.created_at),
        },
    })
}

#[derive(Deserialize)]
struct NameBody {
    name: String,
}

async fn set_default_model(
    State(state): State<AppState>,
    Json(body): Json<NameBody>,
) -> ApiResult<Json<Value>> {
    state.app.resolve_model(Some(&body.name)).await?;
    state.app.settings.set_default_model(&body.name)?;
    Ok(Json(json!({ "default_model": body.name })))
}

#[derive(Deserialize)]
struct ModelSettingsBody {
    name: String,
    num_ctx: Option<u32>,
    /// `null` clears the override; absent leaves it alone.
    #[serde(default, deserialize_with = "double_option")]
    think: Option<Option<bool>>,
    #[serde(default, deserialize_with = "double_option")]
    role: Option<Option<String>>,
}

fn double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

async fn set_model_settings(
    State(state): State<AppState>,
    Json(body): Json<ModelSettingsBody>,
) -> ApiResult<Json<Value>> {
    let mut settings = state.app.resolve_model(Some(&body.name)).await?.settings;
    if let Some(ctx) = body.num_ctx {
        if !(1024..=1_048_576).contains(&ctx) {
            return Err(ApiError::bad("context must be between 1024 and 1048576 tokens"));
        }
        settings.num_ctx = Some(ctx);
    }
    if let Some(think) = body.think {
        settings.think = think;
    }
    if let Some(role) = body.role {
        settings.role = role.filter(|r| !r.is_empty());
    }
    state.app.store.upsert_model(&settings)?;
    Ok(Json(serde_json::to_value(settings).map_err(ApiError::internal)?))
}

async fn remove_model(State(state): State<AppState>, Json(body): Json<NameBody>) -> ApiResult<Json<Value>> {
    let app = &state.app;
    let resolved = app.resolve_model(Some(&body.name)).await?;
    if resolved.provider.kind() == "ollama" {
        resolved.provider.delete(&body.name).await.map_err(AppError::from)?;
    } else if resolved.provider.kind() == "llamacpp" {
        saraswati_core::runtime::stop("llamacpp", "llama-server");
    }
    app.store.delete_model(&body.name)?;
    if app.settings.default_model()?.as_deref() == Some(body.name.as_str()) {
        app.store.delete_setting("default_model")?;
    }
    Ok(Json(json!({ "removed": body.name })))
}

pub(crate) fn sse<S>(stream: S) -> Sse<impl Stream<Item = Result<Event, Infallible>>>
where
    S: Stream<Item = Value> + Send + 'static,
{
    Sse::new(stream.map(|value| Ok(Event::default().data(value.to_string()))))
        .keep_alive(KeepAlive::default())
}

/// Streams pull progress. Closing the connection cancels the download (Ollama resumes it next time).
async fn pull_model(State(state): State<AppState>, Json(body): Json<NameBody>) -> ApiResult<Response> {
    let app = state.app.clone();
    app.ensure_ollama().await?;
    let config = app
        .settings
        .providers()?
        .into_iter()
        .find(|p| p.kind == "ollama")
        .ok_or_else(|| ApiError::bad("no Ollama provider is configured"))?;
    let provider = app.provider(&config.name)?;
    let (out_tx, out_rx) = mpsc::channel::<Value>(64);
    let cancel = CancellationToken::new();
    let guard = cancel.clone().drop_guard();
    let name = body.name.clone();
    tokio::spawn(async move {
        let (tx, mut rx) = mpsc::channel::<PullProgress>(64);
        let forward = out_tx.clone();
        let relay = tokio::spawn(async move {
            while let Some(progress) = rx.recv().await {
                let event = json!({ "type": "progress", "status": progress.status, "total": progress.total, "completed": progress.completed });
                if forward.send(event).await.is_err() {
                    break;
                }
            }
        });
        let result = provider.pull(&name, tx, cancel).await;
        let _ = relay.await;
        let last = match result {
            Ok(()) => json!({ "type": "done", "name": name }),
            Err(saraswati_core::providers::ProviderError::Cancelled) => json!({ "type": "cancelled" }),
            Err(e) => json!({ "type": "error", "message": e.to_string() }),
        };
        let _ = out_tx.send(last).await;
    });
    // The guard lives as long as the response stream: a dropped connection cancels the pull.
    let stream = ReceiverStream::new(out_rx).map(move |value| {
        let _keep = &guard;
        value
    });
    Ok(sse(stream).into_response())
}

#[derive(Deserialize)]
struct ImportBody {
    path: String,
    name: String,
    #[serde(default = "default_import_provider")]
    provider: String,
    #[serde(default = "default_import_ctx")]
    ctx: u32,
    label: Option<String>,
    n_cpu_moe: Option<u32>,
    #[serde(default)]
    cpu_moe: bool,
    kv_cache: Option<String>,
    mmproj: Option<String>,
    origin: Option<String>,
}

fn default_import_provider() -> String {
    "ollama".into()
}

fn default_import_ctx() -> u32 {
    saraswati_core::app::FALLBACK_NUM_CTX
}

async fn import_model(State(state): State<AppState>, Json(body): Json<ImportBody>) -> ApiResult<Json<Value>> {
    let app = &state.app;
    let path = PathBuf::from(body.path.trim().trim_matches('"'));
    if !path.is_absolute() || !path.is_file() {
        return Err(ApiError::bad(format!("{} is not a file (give the full path)", path.display())));
    }
    if path.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() != Some("gguf") {
        return Err(ApiError::bad("only .gguf files can be imported"));
    }
    let name = body.name.trim().to_string();
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c)) {
        return Err(ApiError::bad(
            "the name may contain letters, digits, dashes, underscores, dots and colons",
        ));
    }
    let mut settings = ModelSettings {
        name: name.clone(),
        provider: body.provider.clone(),
        num_ctx: Some(body.ctx),
        label: body.label.clone().filter(|l| !l.is_empty()),
        origin: Some(body.origin.clone().unwrap_or_else(|| format!("imported:{}", path.display()))),
        ..Default::default()
    };
    match body.provider.as_str() {
        "ollama" => {
            app.ensure_ollama().await?;
            let config = app
                .settings
                .providers()?
                .into_iter()
                .find(|p| p.kind == "ollama")
                .ok_or_else(|| ApiError::bad("no Ollama provider"))?;
            settings.provider = config.name.clone();
            app.provider(&config.name)?.import_gguf(&name, &path, None).await.map_err(AppError::from)?;
        }
        "llamacpp" => {
            let spec = LlamaServerSpec {
                model_path: path.clone(),
                alias: name.clone(),
                ctx: body.ctx,
                gpu_layers: None,
                n_cpu_moe: body.n_cpu_moe,
                cpu_moe: body.cpu_moe,
                kv_cache_type: body.kv_cache.clone(),
                mmproj: body.mmproj.clone().map(PathBuf::from),
                extra_args: Vec::new(),
            };
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            settings.notes = Some(json!({ "llama_server": spec, "size_bytes": size }));
        }
        other => return Err(ApiError::bad(format!("unknown provider `{other}`"))),
    }
    app.store.upsert_model(&settings)?;
    Ok(Json(json!({ "imported": name })))
}

#[derive(Deserialize)]
struct BenchBody {
    name: String,
    #[serde(default)]
    contexts: Vec<u32>,
}

async fn bench_model(State(state): State<AppState>, Json(body): Json<BenchBody>) -> ApiResult<Response> {
    let app = state.app.clone();
    let (tx, rx) = mpsc::channel::<Value>(64);
    tokio::spawn(async move {
        let saved = app.store.get_model(&body.name).ok().flatten();
        let own = saved.as_ref().and_then(|m| m.num_ctx).unwrap_or(saraswati_core::app::FALLBACK_NUM_CTX);
        let contexts = if !body.contexts.is_empty() {
            body.contexts.clone()
        } else if saved.as_ref().is_some_and(|m| m.provider == "llamacpp") {
            vec![own]
        } else if own == 8192 {
            vec![8192, 16384]
        } else {
            vec![8192, own]
        };
        let progress_tx = tx.clone();
        let result = saraswati_core::bench::bench_model(&app, &body.name, &contexts, move |step| {
            let _ = progress_tx.try_send(json!({ "type": "progress", "step": step }));
        })
        .await;
        let last = match result {
            Ok(report) => json!({ "type": "done", "report": report }),
            Err(e) => json!({ "type": "error", "message": e.to_string() }),
        };
        let _ = tx.send(last).await;
    });
    Ok(sse(ReceiverStream::new(rx)).into_response())
}

#[derive(Deserialize)]
struct BenchQuery {
    model: Option<String>,
}

async fn benchmarks(
    State(state): State<AppState>,
    Query(query): Query<BenchQuery>,
) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "benchmarks": state.app.store.list_benchmarks(query.model.as_deref())? })))
}

// --- conversations ----------------------------------------------------------------------------

#[derive(Deserialize)]
struct SearchQuery {
    search: Option<String>,
}

async fn list_conversations(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> ApiResult<Json<Value>> {
    let search = query.search.as_deref().map(str::trim).filter(|s| !s.is_empty());
    Ok(Json(json!({ "conversations": state.app.store.list_conversations(search)? })))
}

#[derive(Deserialize, Default)]
struct NewConversation {
    title: Option<String>,
    model: Option<String>,
    system_prompt: Option<String>,
    tool_set: Option<String>,
}

async fn create_conversation(
    State(state): State<AppState>,
    body: Option<Json<NewConversation>>,
) -> ApiResult<Json<Value>> {
    let body = body.map(|b| b.0).unwrap_or_default();
    let conversation = state.app.store.create_conversation(
        body.title.as_deref().filter(|t| !t.trim().is_empty()).unwrap_or("New chat"),
        body.model.as_deref(),
        body.system_prompt.as_deref(),
        body.tool_set.as_deref(),
    )?;
    Ok(Json(serde_json::to_value(conversation).map_err(ApiError::internal)?))
}

async fn get_conversation(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let conversation = state.app.store.get_conversation(&id)?;
    let messages = state.app.store.list_messages(&id)?;
    let running = state.turns.lock().await.contains_key(&id);
    let pending: Vec<_> =
        state.app.approvals.pending().into_iter().filter(|p| p.conversation_id == id).collect();
    Ok(Json(
        json!({ "conversation": conversation, "messages": messages, "running": running, "pending_approvals": pending }),
    ))
}

#[derive(Deserialize)]
struct ConversationPatch {
    title: Option<String>,
    model: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    system_prompt: Option<Option<String>>,
    tool_set: Option<String>,
}

async fn update_conversation(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<ConversationPatch>,
) -> ApiResult<Json<Value>> {
    let mut conversation = state.app.store.get_conversation(&id)?;
    if let Some(title) = body.title.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
        conversation.title = title.chars().take(200).collect();
    }
    if let Some(model) = body.model {
        conversation.model = Some(model);
    }
    if let Some(prompt) = body.system_prompt {
        conversation.system_prompt = prompt.filter(|p| !p.trim().is_empty());
    }
    if let Some(tool_set) = body.tool_set {
        conversation.tool_set = Some(tool_set);
    }
    state.app.store.update_conversation(&conversation)?;
    Ok(Json(serde_json::to_value(conversation).map_err(ApiError::internal)?))
}

async fn delete_conversation(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    if let Some(token) = state.turns.lock().await.remove(&id) {
        token.cancel();
    }
    state.app.store.delete_conversation(&id)?;
    Ok(Json(json!({ "deleted": id })))
}

#[derive(Deserialize, Default)]
struct TurnBody {
    #[serde(default)]
    text: String,
    #[serde(default)]
    images: Vec<String>,
    model: Option<String>,
    think: Option<bool>,
    tool_set: Option<String>,
    /// Drop the last reply and generate it again.
    #[serde(default)]
    regenerate: bool,
    /// Replace the user message with this sequence number (and everything after it) by `text`.
    edit_seq: Option<i64>,
}

/// Runs one turn and streams its events. The turn keeps running if the page goes away (it is
/// stored either way); use the stop route to cancel it.
async fn turn(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<TurnBody>,
) -> ApiResult<Response> {
    let app = state.app.clone();
    app.store.get_conversation(&id)?;
    let messages = app.store.list_messages(&id)?;
    // Nothing is deleted here: the turn removes the old messages itself, and only once the model
    // is ready, so a runtime that is down never costs the person the reply being regenerated.
    let mut truncate_from = None;
    let input = if body.regenerate {
        let last_user = messages
            .iter()
            .rev()
            .find(|m| m.role == "user")
            .ok_or_else(|| ApiError::bad("there is nothing to regenerate"))?;
        truncate_from = Some(last_user.seq + 1);
        None
    } else {
        if body.text.trim().is_empty() && body.images.is_empty() {
            return Err(ApiError::bad("the message is empty"));
        }
        if let Some(seq) = body.edit_seq {
            let target = messages
                .iter()
                .find(|m| m.seq == seq)
                .ok_or_else(|| ApiError::bad("no message with that number"))?;
            if target.role != "user" {
                return Err(ApiError::bad("only your own messages can be edited"));
            }
            truncate_from = Some(seq);
        }
        Some(UserInput { text: body.text.clone(), images: body.images.clone() })
    };
    let options = TurnOptions {
        conversation_id: id.clone(),
        model: body.model.clone(),
        think: body.think,
        tool_sets: body.tool_set.clone(),
        approval: ApprovalMode::Ask,
        max_steps: None,
        num_ctx: None,
        temperature: None,
        truncate_from,
        policy: None,
    };
    let cancel = CancellationToken::new();
    {
        // Check and claim in one step, so two requests cannot both start a turn.
        let mut turns = state.turns.lock().await;
        if turns.contains_key(&id) {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "this conversation is already generating a reply".into(),
            ));
        }
        turns.insert(id.clone(), cancel.clone());
    }
    let (tx, rx) = mpsc::channel::<AgentEvent>(512);
    let (out_tx, out_rx) = mpsc::channel::<Value>(512);
    let relay = tokio::spawn(async move {
        let mut rx = rx;
        while let Some(event) = rx.recv().await {
            // A closed page must not block the turn: keep draining.
            let _ = out_tx.send(serde_json::to_value(&event).unwrap_or(Value::Null)).await;
        }
    });
    let turns = state.clone();
    tokio::spawn(async move {
        let _ = run_turn(&app, input, options, tx, cancel).await;
        let _ = relay.await;
        turns.turns.lock().await.remove(&id);
    });
    Ok(sse(ReceiverStream::new(out_rx)).into_response())
}

async fn stop_turn(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let stopped = match state.turns.lock().await.get(&id) {
        Some(token) => {
            token.cancel();
            true
        }
        None => false,
    };
    Ok(Json(json!({ "stopped": stopped })))
}

#[derive(Deserialize)]
struct ApprovalBody {
    allow: bool,
    #[serde(default)]
    always: bool,
}

/// The approval requests waiting right now (for a page that was reloaded mid-turn).
async fn pending_approvals(State(state): State<AppState>) -> Json<Value> {
    Json(json!({ "pending": state.app.approvals.pending() }))
}

async fn approve(
    State(state): State<AppState>,
    Path(call_id): Path<String>,
    Json(body): Json<ApprovalBody>,
) -> ApiResult<Json<Value>> {
    let resolved = state
        .app
        .approvals
        .resolve(&call_id, ApprovalDecision { allow: body.allow, always: body.allow && body.always });
    if !resolved {
        return Err(ApiError::not_found(
            "that approval request is no longer waiting (it may have timed out)",
        ));
    }
    Ok(Json(json!({ "ok": true })))
}

// --- tools, policy, audit, MCP ----------------------------------------------------------------

async fn tools(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let app = &state.app;
    let policy = app.settings.policy()?;
    let guard = app.guard()?;
    let registry = app.tools();
    let rows: Vec<Value> = registry
        .all()
        .iter()
        .map(|tool| {
            let spec = tool.spec();
            let set = tool.set();
            // The usual tier of the tool; individual calls can still be refused outright.
            let tier = match spec.name.as_str() {
                "read_file" | "list_dir" | "search_files" | "system_status" | "list_apps" => Tier::Auto,
                _ => Tier::Ask,
            };
            let source = if set == "mcp:sauron" {
                "sauron"
            } else if set.starts_with("mcp:") {
                "mcp"
            } else {
                "builtin"
            };
            json!({
                "name": spec.name, "description": spec.description, "parameters": spec.parameters, "set": set,
                "tier": tier, "source": source,
                "always_allow_eligible": tier == Tier::Ask && tool.always_allow_eligible(),
                "always_allow": tool.always_allow_eligible() && guard.is_always_allowed(&spec.name),
                // Marks that cover one action of this tool, for example `sauron__run_action:sauron:reload`.
                "always_allow_actions": policy.always_allow.iter()
                    .filter_map(|key| key.strip_prefix(&format!("{}:", spec.name)).map(str::to_string))
                    .collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(Json(json!({
        "tools": rows,
        "sets": registry.sets(),
        "default_sets": saraswati_core::settings::DEFAULT_TOOL_SETS,
        "policy": policy,
        "max_steps": app.settings.max_steps()?,
        "mcp": app.mcp.status().await,
        "never": [
            "Anything outside the allowed folders",
            "Credentials and secrets: .ssh, .gnupg, browser profiles, password stores, .env files, keyrings",
            "sudo, runas and other ways to raise privileges",
            "Package managers, service managers, and disk, boot or power commands",
            "Opening network listeners or changing the firewall",
            "Saraswati's own data, settings and permissions",
        ],
    })))
}

#[derive(Deserialize)]
struct PolicyBody {
    read_roots: Option<Vec<String>>,
    write_roots: Option<Vec<String>>,
    approval_timeout_secs: Option<u64>,
    max_steps: Option<u32>,
    /// Programs `run_command` may start (names only).
    allowed_programs: Option<Vec<String>>,
}

async fn set_policy(State(state): State<AppState>, Json(body): Json<PolicyBody>) -> ApiResult<Json<Value>> {
    let app = &state.app;
    let mut policy = app.settings.policy()?;
    let parse = |list: Vec<String>| -> Result<Vec<PathBuf>, ApiError> {
        let mut out = Vec::new();
        for text in list {
            let text = text.trim().trim_matches('"').to_string();
            if text.is_empty() {
                continue;
            }
            let path = PathBuf::from(&text);
            if !path.is_absolute() {
                return Err(ApiError::bad(format!("`{text}` is not a full path")));
            }
            // A drive root or the whole home folder would defeat the point of the list.
            if path.parent().is_none() {
                return Err(ApiError::bad(format!("`{text}` is a whole drive; choose a folder")));
            }
            out.push(path);
        }
        Ok(out)
    };
    if let Some(read) = body.read_roots {
        policy.read_roots = parse(read)?;
    }
    if let Some(write) = body.write_roots {
        let write = parse(write)?;
        if write.is_empty() {
            return Err(ApiError::bad(
                "at least one folder tools may write to is needed (it is the working folder)",
            ));
        }
        for root in &write {
            std::fs::create_dir_all(root)
                .map_err(|e| ApiError::bad(format!("could not create {}: {e}", root.display())))?;
        }
        policy.write_roots = write;
    }
    if let Some(seconds) = body.approval_timeout_secs {
        policy.approval_timeout_secs = seconds.clamp(5, 3600);
    }
    if let Some(programs) = body.allowed_programs {
        let mut list = std::collections::BTreeSet::new();
        for name in programs.iter().filter(|n| !n.trim().is_empty()) {
            // Shells, elevation and the other hard-coded categories can never be put on the list.
            list.insert(saraswati_core::direct::listable_program(name).map_err(ApiError::bad)?);
        }
        policy.allowed_programs = list;
    }
    app.settings.set_policy(&policy)?;
    if let Some(steps) = body.max_steps {
        app.settings.set_max_steps(steps)?;
    }
    Ok(Json(json!({ "policy": policy, "max_steps": app.settings.max_steps()? })))
}

#[derive(Deserialize)]
struct AlwaysAllowBody {
    tool: String,
    allow: bool,
}

async fn always_allow(
    State(state): State<AppState>,
    Json(body): Json<AlwaysAllowBody>,
) -> ApiResult<Json<Value>> {
    let app = &state.app;
    let mut policy = app.settings.policy()?;
    if body.allow {
        // The mark is either a tool name or `tool:action id` (one Sauron action).
        let registry = app.tools();
        let tool_name = registry
            .all()
            .iter()
            .map(|t| t.spec().name)
            .filter(|name| body.tool == *name || body.tool.starts_with(&format!("{name}:")))
            .max_by_key(String::len);
        let Some(tool) = tool_name.and_then(|name| registry.get(&name)) else {
            return Err(ApiError::not_found(format!("no tool named `{}`", body.tool)));
        };
        if !tool.always_allow_eligible() {
            return Err(ApiError::bad(format!(
                "`{}` cannot be marked always allow: each of its calls is different, so each one is asked about",
                tool.spec().name
            )));
        }
        policy.always_allow.insert(body.tool);
    } else {
        policy.always_allow.remove(&body.tool);
    }
    app.settings.set_policy(&policy)?;
    Ok(Json(json!({ "always_allow": policy.always_allow })))
}

#[derive(Deserialize)]
struct AuditQuery {
    limit: Option<usize>,
    conversation: Option<String>,
}

async fn audit(State(state): State<AppState>, Query(query): Query<AuditQuery>) -> ApiResult<Json<Value>> {
    let entries =
        state.app.store.list_audit(query.limit.unwrap_or(200).min(2000), query.conversation.as_deref())?;
    Ok(Json(json!({ "entries": entries })))
}

async fn mcp_status(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let path = saraswati_core::paths::mcp_config_path();
    let config = McpConfig::load(&path).map_err(ApiError::bad)?;
    Ok(Json(json!({ "path": path, "config": config, "servers": state.app.mcp.status().await })))
}

async fn set_mcp(State(state): State<AppState>, Json(config): Json<McpConfig>) -> ApiResult<Json<Value>> {
    for name in config.servers.keys() {
        if !saraswati_core::mcp::valid_server_name(name) {
            return Err(ApiError::bad(format!(
                "`{name}` is not a valid server name (letters, digits, dashes, single underscores)"
            )));
        }
    }
    config.save(&saraswati_core::paths::mcp_config_path()).map_err(ApiError::internal)?;
    let servers = state.app.reconnect_mcp().await.map_err(ApiError::bad)?;
    Ok(Json(json!({ "servers": servers })))
}

async fn mcp_reload(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let servers = state.app.reconnect_mcp().await.map_err(ApiError::bad)?;
    Ok(Json(json!({ "servers": servers })))
}

// --- settings ---------------------------------------------------------------------------------

async fn get_settings(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let app = &state.app;
    let server = app.settings.server()?;
    let policy = app.settings.policy()?;
    Ok(Json(json!({
        "providers": app.settings.providers()?,
        "server": {
            "port": server.port,
            "remote_access": server.remote_access,
            "tailscale_address": crate::tailscale_address().map(|a| a.to_string()),
            "lan_access": server.lan_access,
            "lan_address": crate::lan_address().map(|a| a.to_string()),
            // True when this running server is actually listening on the local network.
            "lan_listening": state.lan_url.is_some(),
        },
        "ui": app.settings.ui()?,
        "presets": app.settings.presets()?,
        "max_steps": app.settings.max_steps()?,
        "runtime": { "ollama": OllamaRuntime::load(&app.store) },
        "paths": {
            "data_dir": saraswati_core::paths::data_dir(),
            "database": saraswati_core::paths::db_path(),
            "mcp_config": saraswati_core::paths::mcp_config_path(),
            "models_dir": OllamaModelsDir::get().join("models"),
            "workspace": policy.workspace(),
            "tools_dir": saraswati_core::runtime::tools_dir(),
            "logs": saraswati_core::runtime::log_file("ollama").parent().map(|p| p.to_path_buf()),
        },
        "version": saraswati_core::VERSION,
    })))
}

#[derive(Deserialize)]
struct SettingsBody {
    ui: Option<UiSettings>,
    presets: Option<Vec<Preset>>,
    max_steps: Option<u32>,
    remote_access: Option<bool>,
    lan_access: Option<bool>,
    ollama: Option<OllamaRuntime>,
    providers: Option<Vec<saraswati_core::settings::ProviderConfig>>,
}

async fn set_settings(
    State(state): State<AppState>,
    Json(body): Json<SettingsBody>,
) -> ApiResult<Json<Value>> {
    let app = &state.app;
    let mut restart_needed = false;
    if let Some(mut ui) = body.ui {
        ui.scale = ui.scale.clamp(0.75, 3.0);
        if ui.theme != "dark" && ui.theme != "light" {
            return Err(ApiError::bad("theme must be dark or light"));
        }
        app.settings.set_ui(&ui)?;
    }
    if let Some(presets) = body.presets {
        if presets.iter().any(|p| p.name.trim().is_empty()) {
            return Err(ApiError::bad("every preset needs a name"));
        }
        app.settings.set_presets(&presets)?;
    }
    if let Some(steps) = body.max_steps {
        app.settings.set_max_steps(steps)?;
    }
    if let Some(remote) = body.remote_access {
        let mut server = app.settings.server()?;
        if server.remote_access != remote {
            server.remote_access = remote;
            app.settings.set_server(&server)?;
            restart_needed = true;
        }
    }
    if let Some(lan) = body.lan_access {
        let mut server = app.settings.server()?;
        if server.lan_access != lan {
            server.lan_access = lan;
            app.settings.set_server(&server)?;
            restart_needed = true;
        }
    }
    if let Some(ollama) = body.ollama {
        if let Some(kind) = &ollama.kv_cache_type
            && !["f16", "q8_0", "q4_0"].contains(&kind.as_str())
        {
            return Err(ApiError::bad("KV cache type must be f16, q8_0 or q4_0"));
        }
        if ollama != OllamaRuntime::load(&app.store) {
            ollama.save(&app.store)?;
            restart_needed = true;
        }
    }
    if let Some(providers) = body.providers {
        for provider in &providers {
            if !["ollama", "llamacpp", "openai"].contains(&provider.kind.as_str()) {
                return Err(ApiError::bad(format!("unknown provider kind `{}`", provider.kind)));
            }
            if !(provider.url.starts_with("http://") || provider.url.starts_with("https://")) {
                return Err(ApiError::bad(format!("`{}` is not an http(s) URL", provider.url)));
            }
            if provider.name.trim().is_empty() {
                return Err(ApiError::bad("every provider needs a name"));
            }
        }
        app.settings.set_providers(&providers)?;
    }
    let mut value = get_settings(State(state.clone())).await?.0;
    value["restart_needed"] = json!(restart_needed);
    Ok(Json(value))
}

// --- opening the UI from another device ------------------------------------------------------

/// The addresses that open this UI, each with the token in its fragment, and a QR code for the
/// local-network one (scan it with a phone on the same Wi-Fi). Only a caller that already holds
/// the token can ask for this.
async fn remote_link(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let server = state.app.settings.server()?;
    Ok(Json(json!({
        "local": state.local_url,
        "lan": state.lan_url,
        "lan_qr_svg": state.lan_url.as_deref().and_then(crate::qr_svg),
        "lan_enabled": server.lan_access,
        "lan_listening": state.lan_url.is_some(),
        "lan_address": crate::lan_address().map(|a| a.to_string()),
        // The port this server is really listening on (it can differ from the saved one: `serve --port`).
        "port": state.local_url.split(':').nth(2).and_then(|rest| rest.split('/').next()).and_then(|p| p.parse::<u16>().ok()).unwrap_or(server.port),
    })))
}

// --- Hugging Face -----------------------------------------------------------------------------

fn hf_error(error: saraswati_core::hf::HfError) -> ApiError {
    use saraswati_core::hf::HfError;
    let status = match &error {
        HfError::NotFound(_) => StatusCode::NOT_FOUND,
        HfError::NeedsToken(_) => StatusCode::FORBIDDEN,
        HfError::Invalid(_) | HfError::Disk(_) => StatusCode::BAD_REQUEST,
        _ => StatusCode::BAD_GATEWAY,
    };
    ApiError(status, error.to_string())
}

#[derive(Deserialize)]
struct HfSearchQuery {
    q: String,
    limit: Option<usize>,
}

async fn hf_search(Query(query): Query<HfSearchQuery>) -> ApiResult<Json<Value>> {
    if query.q.trim().is_empty() {
        return Ok(Json(json!({ "models": [] })));
    }
    let client = saraswati_core::hf::HfClient::default();
    let models = client.search(&query.q, query.limit.unwrap_or(20)).await.map_err(hf_error)?;
    Ok(Json(json!({ "models": models, "token_set": client.has_token() })))
}

#[derive(Deserialize)]
struct HfFilesQuery {
    repo: String,
}

async fn hf_files(
    State(state): State<AppState>,
    Query(query): Query<HfFilesQuery>,
) -> ApiResult<Json<Value>> {
    let client = saraswati_core::hf::HfClient::default();
    let model = client.model(&query.repo).await.map_err(hf_error)?;
    let files = client.files(&query.repo).await.map_err(hf_error)?;
    let budget = state.app.budget().await;
    let folder = saraswati_core::hf::download_dir(&query.repo);
    let rows: Vec<Value> = files
        .iter()
        .map(|file| {
            let fit = catalog::fit_unknown(
                file.size_bytes,
                default_ctx(),
                budget.vram_budget_gb,
                budget.ram_available_gb,
            );
            let local = folder.join(file.path.rsplit('/').next().unwrap_or(&file.path));
            json!({ "file": file, "fit": fit, "downloaded": local.is_file() })
        })
        .collect();
    Ok(Json(json!({ "model": model, "files": rows, "budget": budget, "folder": folder })))
}

fn default_ctx() -> u32 {
    saraswati_core::app::FALLBACK_NUM_CTX
}

#[derive(Deserialize)]
struct HfPullBody {
    repo: String,
    file: String,
    name: Option<String>,
    ctx: Option<u32>,
    #[serde(default = "default_hf_provider")]
    provider: String,
    n_cpu_moe: Option<u32>,
    /// A vision projector file from the same repository, downloaded alongside.
    mmproj: Option<String>,
}

fn default_hf_provider() -> String {
    "llamacpp".into()
}

/// Downloads a GGUF file and registers it as a model, streaming progress. Closing the connection
/// cancels the download; what was fetched is kept and the next attempt resumes.
async fn hf_pull(State(state): State<AppState>, Json(body): Json<HfPullBody>) -> ApiResult<Response> {
    if body.provider != "llamacpp" && body.provider != "ollama" {
        return Err(ApiError::bad("provider must be llamacpp or ollama"));
    }
    let name = body.name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| {
        let stem = body.file.rsplit('/').next().unwrap_or(&body.file);
        stem.strip_suffix(".gguf")
            .unwrap_or(stem)
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '-' })
            .collect()
    });
    if !saraswati_core::app::valid_model_name(&name) {
        return Err(ApiError::bad(
            "the model name may contain letters, digits, dashes, underscores, dots and colons",
        ));
    }
    let app = state.app.clone();
    let (out_tx, out_rx) = mpsc::channel::<Value>(64);
    let cancel = CancellationToken::new();
    let guard = cancel.clone().drop_guard();
    tokio::spawn(async move {
        let client = saraswati_core::hf::HfClient::default();
        let mut paths = Vec::new();
        let mut failure: Option<Value> = None;
        // A model from Saraswati's own list brings the rest of what it needs: the other parts
        // of a split file, its vision projector, and the flags it is started with. Those flags
        // come from the catalog only, never from the request.
        let known = catalog::for_hf_file(&body.repo, &body.file);
        let projector = body.mmproj.clone().or_else(|| known.as_ref().and_then(|e| e.hf_mmproj.clone()));
        let extras = known.as_ref().map(|e| e.hf_extra_files.clone()).unwrap_or_default();
        let wanted: Vec<String> =
            std::iter::once(body.file.clone()).chain(extras).chain(projector.clone()).collect();
        for file in &wanted {
            let (tx, mut rx) = mpsc::channel::<saraswati_core::hf::DownloadProgress>(64);
            let forward = out_tx.clone();
            let label = file.clone();
            let relay = tokio::spawn(async move {
                while let Some(p) = rx.recv().await {
                    let event = json!({ "type": "progress", "file": label, "status": p.status, "completed": p.completed, "total": p.total, "bytes_per_sec": p.bytes_per_sec });
                    if forward.send(event).await.is_err() {
                        break;
                    }
                }
            });
            let result = client.download(&body.repo, file, tx, cancel.clone()).await;
            let _ = relay.await;
            match result {
                Ok(path) => paths.push(path),
                Err(saraswati_core::hf::HfError::Cancelled) => {
                    failure = Some(json!({ "type": "cancelled" }));
                    break;
                }
                Err(e) => {
                    failure = Some(json!({ "type": "error", "message": e.to_string() }));
                    break;
                }
            }
        }
        let last = match failure {
            Some(event) => event,
            None => {
                let registration = saraswati_core::app::GgufRegistration {
                    name: name.clone(),
                    path: paths[0].clone(),
                    provider: body.provider.clone(),
                    ctx: body.ctx.unwrap_or(saraswati_core::app::FALLBACK_NUM_CTX),
                    origin: Some(format!("huggingface:{}/{}", body.repo, body.file)),
                    n_cpu_moe: body.n_cpu_moe.or(known.as_ref().and_then(|e| e.n_cpu_moe)),
                    // The projector, when there is one, was fetched last.
                    mmproj: projector.as_ref().and_then(|_| paths.last().cloned()),
                    extra_args: known.as_ref().map(|e| e.extra_args.clone()).unwrap_or_default(),
                    label: known.as_ref().and_then(|e| e.label.clone()),
                    ..Default::default()
                };
                match app.register_gguf(registration).await {
                    Ok(_) => json!({ "type": "done", "name": name, "path": paths[0] }),
                    Err(e) => {
                        json!({ "type": "error", "message": format!("downloaded, but could not register the model: {e}") })
                    }
                }
            }
        };
        let _ = out_tx.send(last).await;
    });
    let stream = ReceiverStream::new(out_rx).map(move |value| {
        let _keep = &guard;
        value
    });
    Ok(sse(stream).into_response())
}

async fn hf_token_status() -> Json<Value> {
    let from_env = std::env::var("HF_TOKEN").is_ok_and(|v| !v.trim().is_empty());
    let set = saraswati_core::hf::token().is_some();
    Json(
        json!({ "set": set, "source": if from_env { Some("environment") } else if set { Some("file") } else { None } }),
    )
}

#[derive(Deserialize)]
struct HfTokenBody {
    token: String,
}

async fn hf_token_set(Json(body): Json<HfTokenBody>) -> ApiResult<Json<Value>> {
    saraswati_core::hf::save_token(&body.token).map_err(hf_error)?;
    Ok(Json(json!({ "set": true, "source": "file" })))
}

async fn hf_token_clear() -> ApiResult<Json<Value>> {
    saraswati_core::hf::clear_token().map_err(hf_error)?;
    Ok(hf_token_status().await)
}
