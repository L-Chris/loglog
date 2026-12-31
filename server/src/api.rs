//! 管理员查询 API：GET /api/projects、GET /api/logs。
//! 响应禁止缓存；不开放跨域（不加任何 CORS 头）。

use std::collections::HashMap;

use axum::extract::{Query, Request, State};
use axum::http::{header, HeaderValue};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::Engine;

use crate::db::{self, LogQuery};
use crate::error::AppError;
use crate::state::SharedState;

pub async fn projects(State(state): State<SharedState>) -> impl IntoResponse {
    let projects: Vec<_> = state
        .config
        .projects
        .iter()
        .map(|p| serde_json::json!({ "id": p.id, "name": p.name }))
        .collect();
    Json(serde_json::json!({ "projects": projects }))
}

const KNOWN_PARAMS: [&str; 9] = [
    "project_id",
    "environment",
    "from",
    "to",
    "level",
    "user_id",
    "session_id",
    "q",
    "cursor",
];

pub async fn logs(
    State(state): State<SharedState>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<impl IntoResponse, AppError> {
    for key in params.keys() {
        if !KNOWN_PARAMS.contains(&key.as_str()) {
            return Err(AppError::bad_request(format!("unknown parameter: {key}")));
        }
    }
    let project_id = params
        .get("project_id")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::bad_request("project_id is required"))?;
    if !state.config.projects.iter().any(|p| &p.id == project_id) {
        return Err(AppError::not_found("unknown project"));
    }

    let mut q = LogQuery {
        project_id: project_id.clone(),
        environment: params.get("environment").cloned(),
        ..Default::default()
    };
    for name in ["from", "to"] {
        if let Some(raw) = params.get(name) {
            let v: i64 = raw.parse().map_err(|_| {
                AppError::bad_request(format!("{name}: UTC milliseconds integer required"))
            })?;
            if name == "from" {
                q.from = Some(v);
            } else {
                q.to = Some(v);
            }
        }
    }
    if let Some(level) = params.get("level") {
        if !matches!(level.as_str(), "debug" | "info" | "warn" | "error") {
            return Err(AppError::bad_request("level: debug / info / warn / error"));
        }
        q.level = Some(level.clone());
    }
    q.user_id = params.get("user_id").cloned();
    q.session_id = params.get("session_id").cloned();
    q.q = params.get("q").cloned();
    if let Some(raw) = params.get("cursor") {
        q.cursor = Some(decode_cursor(raw)?);
    }

    let (items, next) = db::query_logs(&state.read, &q).await.map_err(|e| {
        tracing::error!("query failed: {e}");
        AppError::internal()
    })?;
    Ok(Json(serde_json::json!({
        "items": items,
        "next_cursor": next.map(|(ts, id)| encode_cursor(ts, id)),
    })))
}

fn encode_cursor(ts: i64, id: i64) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(format!("{ts}:{id}"))
}

fn decode_cursor(raw: &str) -> Result<(i64, i64), AppError> {
    let bad = || AppError::bad_request("cursor: invalid");
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(raw)
        .map_err(|_| bad())?;
    let text = String::from_utf8(bytes).map_err(|_| bad())?;
    let (ts, id) = text.split_once(':').ok_or_else(bad)?;
    Ok((
        ts.parse().map_err(|_| bad())?,
        id.parse().map_err(|_| bad())?,
    ))
}

/// /api 响应统一禁止缓存。
pub async fn no_store(req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}
