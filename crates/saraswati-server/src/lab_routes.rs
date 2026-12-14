//! `/api/lab/...`: the Lab's status, datasets, jobs and the base-against-result comparison.

use std::path::PathBuf;

use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use saraswati_core::permissions::Tier;
use saraswati_core::providers::{ChatMessage, ChatRequest, Role, chat_collect};
use saraswati_core::{jobs, lab, lab_data};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::routes::{ApiError, ApiResult, AppState};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/lab/status", get(status))
        .route("/lab/setup", post(setup))
        .route("/lab/dataset/check", post(dataset_check))
        .route("/lab/finetune", post(finetune))
        .route("/lab/heretic", post(heretic))
        .route("/lab/jobs", get(job_list))
        .route("/lab/jobs/{id}", get(job_one).delete(job_remove))
        .route("/lab/jobs/{id}/log", get(job_log))
        .route("/lab/jobs/{id}/cancel", post(job_cancel))
        .route("/lab/compare", post(compare))
}

async fn status(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let status = lab::status(&state.app).await;
    Ok(Json(serde_json::to_value(status).map_err(ApiError::internal)?))
}

#[derive(Deserialize)]
struct SetupBody {
    tool: String,
}

async fn setup(State(state): State<AppState>, Json(body): Json<SetupBody>) -> ApiResult<Json<Value>> {
    let job = lab::start_setup(&state.app, &body.tool).map_err(ApiError::bad)?;
    Ok(Json(json!({ "job": job })))
}

/// A dataset named in the browser must be inside the folders Saraswati may read, the same rule
/// as for the model's own file tools: the page can be open on another device.
fn readable(state: &AppState, path: &str) -> ApiResult<PathBuf> {
    let guard = state.app.guard()?;
    let cleared = guard.check_read(path);
    if cleared.verdict.tier == Tier::Never {
        return Err(ApiError::bad(format!(
            "{path}: {}. Put the dataset in the workspace folder, or add its folder to the allowed folders on the Tools screen.",
            cleared.verdict.reason
        )));
    }
    Ok(cleared.path)
}

#[derive(Deserialize)]
struct DatasetBody {
    path: String,
}

async fn dataset_check(
    State(state): State<AppState>,
    Json(body): Json<DatasetBody>,
) -> ApiResult<Json<Value>> {
    let path = readable(&state, body.path.trim())?;
    let report = tokio::task::spawn_blocking(move || lab_data::validate_dataset(&path))
        .await
        .map_err(ApiError::internal)?
        .map_err(ApiError::bad)?;
    Ok(Json(serde_json::to_value(report).map_err(ApiError::internal)?))
}

async fn finetune(
    State(state): State<AppState>,
    Json(mut config): Json<lab::FinetuneConfig>,
) -> ApiResult<Json<Value>> {
    if let Some(dataset) = config.dataset.take() {
        config.dataset = Some(readable(&state, &dataset.to_string_lossy())?);
    }
    if config.smoke {
        let name = std::mem::take(&mut config.name);
        config = lab::FinetuneConfig { base: config.base, ..lab::FinetuneConfig::smoke() };
        if !name.is_empty() {
            config.name = name;
        }
    } else if matches!(config.preset.as_str(), "quick" | "standard") {
        let preset = config.preset.clone();
        config.apply_preset(&preset).map_err(ApiError::bad)?;
    }
    let job = lab::start_finetune(&state.app, config).await.map_err(ApiError::bad)?;
    Ok(Json(json!({ "job": job })))
}

async fn heretic(
    State(state): State<AppState>,
    Json(config): Json<lab::HereticConfig>,
) -> ApiResult<Json<Value>> {
    let job = lab::start_heretic(&state.app, config).await.map_err(ApiError::bad)?;
    Ok(Json(json!({ "job": job })))
}

fn job_json(job: &saraswati_core::store::Job) -> Value {
    let summary = job
        .result
        .as_ref()
        .and_then(|r| r.get("details"))
        .map(|details| lab::summarize_result(&job.kind, details))
        .unwrap_or_default();
    json!({ "job": job, "summary": summary })
}

async fn job_list(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let all = jobs::list(&state.app.store).map_err(ApiError::internal)?;
    Ok(Json(json!({ "jobs": all.iter().map(job_json).collect::<Vec<_>>() })))
}

fn find(state: &AppState, id: &str) -> ApiResult<saraswati_core::store::Job> {
    // Ids are UUIDs made by Saraswati; anything else is not a job (and never a path).
    if id.len() > 64 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(ApiError::not_found("no such job"));
    }
    jobs::get(&state.app.store, id).map_err(|_| ApiError::not_found("no such job"))
}

async fn job_one(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    Ok(Json(job_json(&find(&state, &id)?)))
}

#[derive(Deserialize)]
struct LogQuery {
    #[serde(default)]
    offset: u64,
}

async fn job_log(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<LogQuery>,
) -> ApiResult<Json<Value>> {
    let job = find(&state, &id)?;
    let finished = !matches!(job.status.as_str(), "queued" | "running");
    let chunk = jobs::read_log(&job.id, query.offset, 512 * 1024, finished).map_err(ApiError::internal)?;
    let events = jobs::events(&chunk.text);
    // The page shows ordinary lines as the log and draws the structured ones.
    let plain: String = chunk
        .text
        .lines()
        .filter(|line| !line.trim_start().starts_with(jobs::EVENT_PREFIX))
        .flat_map(|line| [line, "\n"])
        .collect();
    Ok(Json(json!({
        "text": plain,
        "events": events,
        "next_offset": chunk.next_offset,
        "size": chunk.size,
        "status": job.status,
    })))
}

async fn job_cancel(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let job = find(&state, &id)?;
    let after = jobs::cancel(&state.app.store, &job.id).map_err(ApiError::internal)?;
    Ok(Json(job_json(&after)))
}

async fn job_remove(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let job = find(&state, &id)?;
    jobs::remove(&state.app.store, &job.id).map_err(|e| ApiError::bad(e.to_string()))?;
    Ok(Json(json!({ "removed": job.id })))
}

#[derive(Deserialize)]
struct CompareBody {
    prompt: String,
    /// Two installed models, answered one after the other (one model fits on the GPU at a time).
    models: Vec<String>,
}

async fn compare(State(state): State<AppState>, Json(body): Json<CompareBody>) -> ApiResult<Json<Value>> {
    let prompt = body.prompt.trim();
    if prompt.is_empty() || prompt.len() > 4000 {
        return Err(ApiError::bad("give a prompt of up to 4,000 characters"));
    }
    if body.models.is_empty() || body.models.len() > 2 {
        return Err(ApiError::bad("name one or two models"));
    }
    let mut answers = Vec::new();
    for name in &body.models {
        let resolved = state.app.resolve_model(Some(name)).await?;
        state.app.prepare_model(&resolved).await?;
        let request = ChatRequest {
            model: resolved.name.clone(),
            messages: vec![ChatMessage::text(Role::User, prompt)],
            tools: Vec::new(),
            think: Some(false),
            num_ctx: resolved.settings.num_ctx.or(Some(saraswati_core::app::FALLBACK_NUM_CTX)),
            temperature: Some(0.0),
            seed: Some(7),
            max_tokens: Some(400),
            keep_alive: None,
        };
        let answer = match chat_collect(resolved.provider.as_ref(), request).await {
            Ok((message, stats)) => json!({
                "model": resolved.name,
                "label": resolved.settings.label,
                "reply": message.content.trim(),
                "tokens_per_sec": stats.tokens_per_sec(),
            }),
            Err(error) => json!({ "model": resolved.name, "error": error.to_string() }),
        };
        answers.push(answer);
    }
    Ok(Json(json!({ "prompt": prompt, "answers": answers })))
}
