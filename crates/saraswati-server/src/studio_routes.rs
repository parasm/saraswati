//! `/api/studio/...`: the Studio's models, the picture or clip being made, and what was made.

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use saraswati_core::hf::HfError;
use saraswati_core::store::Generation;
use saraswati_core::studio::{self, GenerateRequest, PullProgress};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::ReceiverStream;
use tokio_util::sync::CancellationToken;

use crate::routes::{ApiError, ApiResult, AppState, sse};

/// A request may carry one picture (to change, or to start a clip from) as base64.
const GENERATE_BODY_LIMIT: usize = 40 * 1024 * 1024;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/studio/status", get(status))
        .route("/studio/models/pull", post(pull))
        .route("/studio/models/remove", post(remove_model))
        .route("/studio/generate", post(generate).layer(DefaultBodyLimit::max(GENERATE_BODY_LIMIT)))
        .route("/studio/generations", get(list))
        .route("/studio/generations/{id}", get(one).delete(remove))
        .route("/studio/generations/{id}/file", get(file))
        .route("/studio/generations/{id}/cancel", post(cancel))
}

async fn status(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let status = studio::status(&state.app).await;
    Ok(Json(serde_json::to_value(status).map_err(ApiError::internal)?))
}

#[derive(Deserialize)]
struct ModelBody {
    model: String,
}

/// Downloads a model's missing files, streaming progress. Closing the connection cancels the
/// download; what was fetched is kept and the next attempt resumes.
async fn pull(State(_state): State<AppState>, Json(body): Json<ModelBody>) -> ApiResult<Response> {
    if studio::find(&body.model).is_none() {
        return Err(ApiError::bad(format!("`{}` is not a Studio model", body.model)));
    }
    let (out_tx, out_rx) = mpsc::channel::<Value>(64);
    let cancel = CancellationToken::new();
    let guard = cancel.clone().drop_guard();
    tokio::spawn(async move {
        let (tx, mut rx) = mpsc::channel::<PullProgress>(64);
        let forward = out_tx.clone();
        let relay = tokio::spawn(async move {
            while let Some(p) = rx.recv().await {
                let mut event = serde_json::to_value(&p).unwrap_or_else(|_| json!({}));
                event["type"] = json!("progress");
                if forward.send(event).await.is_err() {
                    break;
                }
            }
        });
        let result = studio::pull(&body.model, tx, cancel).await;
        let _ = relay.await;
        let last = match result {
            Ok(()) => json!({ "type": "done", "model": body.model }),
            Err(HfError::Cancelled) => json!({ "type": "cancelled" }),
            Err(e) => json!({ "type": "error", "message": e.to_string() }),
        };
        let _ = out_tx.send(last).await;
    });
    let stream = ReceiverStream::new(out_rx).map(move |value| {
        let _keep = &guard;
        value
    });
    Ok(sse(stream).into_response())
}

async fn remove_model(State(state): State<AppState>, Json(body): Json<ModelBody>) -> ApiResult<Json<Value>> {
    let freed = studio::remove_model(&state.app.store, &body.model).map_err(ApiError::bad)?;
    Ok(Json(json!({ "removed": body.model, "freed_bytes": freed })))
}

/// Starts a picture or a clip and answers at once; the page then asks how it is going.
async fn generate(
    State(state): State<AppState>,
    Json(request): Json<GenerateRequest>,
) -> ApiResult<Json<Value>> {
    let (generation, body) = studio::begin(&state.app, &request).map_err(ApiError::bad)?;
    let app = state.app.clone();
    let id = generation.id.clone();
    tokio::spawn(async move {
        studio::run(app, &id, body).await;
    });
    Ok(Json(json!({ "generation": generation })))
}

#[derive(Deserialize)]
struct ListQuery {
    #[serde(default)]
    limit: Option<usize>,
}

async fn list(State(state): State<AppState>, Query(query): Query<ListQuery>) -> ApiResult<Json<Value>> {
    let all = studio::list(&state.app.store, query.limit.unwrap_or(60)).map_err(ApiError::internal)?;
    Ok(Json(json!({ "generations": all })))
}

fn find(state: &AppState, id: &str) -> ApiResult<Generation> {
    // Ids are UUIDs made by Saraswati; anything else is not a generation (and never a path).
    if id.len() > 64 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(ApiError::not_found("no such picture or clip"));
    }
    studio::get(&state.app.store, id).map_err(|_| ApiError::not_found("no such picture or clip"))
}

async fn one(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "generation": find(&state, &id)? })))
}

async fn cancel(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let generation = find(&state, &id)?;
    let after = studio::cancel(&state.app.store, &generation.id).map_err(ApiError::internal)?;
    Ok(Json(json!({ "generation": after })))
}

async fn remove(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let generation = find(&state, &id)?;
    studio::remove(&state.app.store, &generation.id).map_err(ApiError::bad)?;
    Ok(Json(json!({ "removed": generation.id })))
}

fn media_type(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or_default() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "webm" => "video/webm",
        "mp4" => "video/mp4",
        _ => "application/octet-stream",
    }
}

/// The picture or clip itself. Like every `/api` route it needs the token, so the page fetches
/// it and shows it from memory instead of pointing an `<img>` at this address.
async fn file(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<Response> {
    let generation = find(&state, &id)?;
    let path = studio::output_file(&generation).ok_or_else(|| {
        ApiError::not_found("this one has no file (it did not finish, or the file was deleted)")
    })?;
    let bytes = tokio::fs::read(&path).await.map_err(ApiError::internal)?;
    let name = generation.file.clone().unwrap_or_default();
    let mut response = Response::new(Body::from(bytes));
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(media_type(&name)));
    // The file of a finished generation never changes.
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=31536000, immutable"));
    if let Ok(value) = HeaderValue::from_str(&format!("inline; filename=\"saraswati-{name}\"")) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::media_type;

    #[test]
    fn results_are_served_with_their_own_type() {
        assert_eq!(media_type("abc.png"), "image/png");
        assert_eq!(media_type("abc.webm"), "video/webm");
        assert_eq!(media_type("abc"), "application/octet-stream");
    }
}
