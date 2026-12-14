//! `/api/comfyui...`: whether the ComfyUI that comes with Saraswati is running, and starting,
//! stopping and opening it. ComfyUI itself is never passed through this server: it has no
//! sign-in, so it answers on this computer only.

use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use saraswati_core::comfyui;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::routes::{ApiError, ApiResult, AppState};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/comfyui", get(status))
        .route("/comfyui/start", post(start))
        .route("/comfyui/stop", post(stop))
        .route("/comfyui/open", post(open))
}

async fn status() -> ApiResult<Json<Value>> {
    Ok(Json(serde_json::to_value(comfyui::status().await).map_err(ApiError::internal)?))
}

#[derive(Deserialize, Default)]
struct StartBody {
    /// Let ComfyUI's page reach the internet and switch its cloud nodes on.
    #[serde(default)]
    online: bool,
}

async fn start(State(state): State<AppState>, body: Option<Json<StartBody>>) -> ApiResult<Json<Value>> {
    let online = body.map(|Json(b)| b.online).unwrap_or(false);
    let status = comfyui::start(&state.app, online).await.map_err(ApiError::bad)?;
    Ok(Json(serde_json::to_value(status).map_err(ApiError::internal)?))
}

#[derive(Deserialize, Default)]
struct StopBody {
    #[serde(default)]
    force: bool,
}

async fn stop(body: Option<Json<StopBody>>) -> ApiResult<Json<Value>> {
    let force = body.map(|Json(b)| b.force).unwrap_or(false);
    let stopped = comfyui::stop(force).await.map_err(ApiError::bad)?;
    Ok(Json(json!({ "stopped": stopped })))
}

/// Opens ComfyUI in the browser of the computer Saraswati runs on (its address is fixed).
async fn open() -> ApiResult<Json<Value>> {
    let url = comfyui::open().await.map_err(ApiError::bad)?;
    Ok(Json(json!({ "opened": url })))
}
