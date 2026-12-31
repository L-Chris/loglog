//! POST /v1/logs 写入接口与跨域预检。
//! 整批先校验再写入；错误不回显原始内容；凭据只从请求头读取，不进日志。

use std::net::{IpAddr, SocketAddr};

use axum::body::Body;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::auth::lookup_write_key;
use crate::config::Platform;
use crate::db::{self, StoredEvent};
use crate::error::AppError;
use crate::ratelimit::{KIND_IP, KIND_PROJECT};
use crate::state::SharedState;

pub const MAX_BODY: usize = 64 * 1024;
const MAX_EVENTS: usize = 20;
const MAX_MESSAGE: usize = 4 * 1024;
const MAX_ID_BYTES: usize = 128;
const MAX_CONTEXT_KEYS: usize = 32;
const MAX_CONTEXT_BYTES: usize = 8 * 1024;

/// 与 SDK 一致：键名小写后做子串匹配即丢弃。
const SENSITIVE_KEYS: [&str; 4] = ["password", "authorization", "cookie", "token"];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    environment: String,
    #[serde(default)]
    release: Option<String>,
    events: Vec<RawEvent>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEvent {
    event_id: String,
    timestamp: String,
    level: Level,
    message: String,
    #[serde(default)]
    user_id: Option<String>,
    #[serde(default)]
    session_id: Option<String>,
    #[serde(default)]
    context: Option<Map<String, Value>>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    fn as_str(self) -> &'static str {
        match self {
            Level::Debug => "debug",
            Level::Info => "info",
            Level::Warn => "warn",
            Level::Error => "error",
        }
    }
}

fn retry_after_err(secs: u64) -> AppError {
    AppError::new(StatusCode::TOO_MANY_REQUESTS, "rate limited").with_header(
        header::RETRY_AFTER,
        HeaderValue::from_str(&secs.to_string()).unwrap(),
    )
}

/// trust_proxy 开启时取 X-Forwarded-For 最右端（可信单跳代理追加的值），
/// 否则使用连接对端地址。
fn client_ip(state: &SharedState, headers: &HeaderMap, addr: SocketAddr) -> String {
    if state.config.trust_proxy {
        if let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
            if let Some(last) = xff.split(',').next_back() {
                if let Ok(ip) = last.trim().parse::<IpAddr>() {
                    return ip.to_string();
                }
            }
        }
    }
    addr.ip().to_string()
}

fn origin_of(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::ORIGIN).and_then(|v| v.to_str().ok())
}

pub async fn post_logs(
    State(state): State<SharedState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Body,
) -> Result<impl IntoResponse, AppError> {
    let now = chrono::Utc::now();
    let ip = client_ip(&state, &headers, addr);
    state
        .limiter
        .check(
            KIND_IP,
            &ip,
            state.config.limits.ip_batches_per_minute,
            now.timestamp(),
        )
        .map_err(retry_after_err)?;

    let (idx, platform) = lookup_write_key(&state, &headers)
        .ok_or_else(|| AppError::unauthorized("invalid write key"))?;
    let project = &state.config.projects[idx];

    if platform == Platform::Web {
        let origin = origin_of(&headers).ok_or_else(|| AppError::forbidden("origin required"))?;
        if !project.allowed_origins.iter().any(|o| o == origin) {
            return Err(AppError::forbidden("origin not allowed"));
        }
    }

    state
        .limiter
        .check(
            KIND_PROJECT,
            &project.id,
            state.config.limits.project_batches_per_minute,
            now.timestamp(),
        )
        .map_err(retry_after_err)?;

    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let essence = content_type.split(';').next().unwrap_or("").trim();
    if !essence.eq_ignore_ascii_case("application/json") {
        return Err(AppError::bad_request(
            "Content-Type must be application/json",
        ));
    }

    let bytes = axum::body::to_bytes(body, MAX_BODY)
        .await
        .map_err(|_| AppError::new(StatusCode::PAYLOAD_TOO_LARGE, "body exceeds 64 KiB"))?;

    let mut de = serde_json::Deserializer::from_slice(&bytes);
    let batch: Batch = serde_path_to_error::deserialize(&mut de).map_err(|err| {
        let path = err.path().to_string();
        let inner = err.into_inner();
        let kind = if inner.is_syntax() {
            "malformed JSON"
        } else if inner.is_eof() {
            "unexpected end of JSON"
        } else {
            "invalid value or unknown field"
        };
        AppError::bad_request(format!("{kind} at {path}"))
    })?;
    de.end()
        .map_err(|_| AppError::bad_request("trailing data after JSON body"))?;

    let events = validate_batch(&batch)?;
    let received_at = now.timestamp_millis();
    let (accepted, duplicates) = db::insert_batch(
        &state.write,
        &project.id,
        platform.as_str(),
        &batch.environment,
        batch.release.as_deref(),
        received_at,
        &events,
    )
    .await
    .map_err(|e| {
        tracing::error!("insert failed: {e}");
        AppError::internal()
    })?;

    Ok(Json(serde_json::json!({
        "accepted": accepted,
        "duplicates": duplicates,
    })))
}

fn validate_batch(batch: &Batch) -> Result<Vec<StoredEvent>, AppError> {
    let bad = |msg: String| AppError::bad_request(msg);
    if batch.environment.is_empty() || batch.environment.len() > 32 {
        return Err(bad("environment: required, at most 32 bytes".into()));
    }
    if let Some(r) = &batch.release {
        if r.len() > 64 {
            return Err(bad("release: at most 64 bytes".into()));
        }
    }
    if batch.events.is_empty() || batch.events.len() > MAX_EVENTS {
        return Err(bad(format!("events: 1 to {MAX_EVENTS} items required")));
    }
    let mut out = Vec::with_capacity(batch.events.len());
    for (i, ev) in batch.events.iter().enumerate() {
        let at = |field: &str, msg: &str| bad(format!("events[{i}].{field}: {msg}"));
        let uuid =
            uuid::Uuid::parse_str(&ev.event_id).map_err(|_| at("event_id", "must be a UUID v4"))?;
        if uuid.get_version_num() != 4 || uuid.get_variant() != uuid::Variant::RFC4122 {
            return Err(at("event_id", "must be a UUID v4"));
        }
        let timestamp_ms = parse_timestamp(&ev.timestamp).ok_or_else(|| {
            at(
                "timestamp",
                "must be RFC 3339 UTC with millisecond precision",
            )
        })?;
        if ev.message.is_empty() || ev.message.len() > MAX_MESSAGE {
            return Err(at("message", "non-empty, at most 4 KiB"));
        }
        for (field, value) in [("user_id", &ev.user_id), ("session_id", &ev.session_id)] {
            if let Some(v) = value {
                if v.len() > MAX_ID_BYTES {
                    return Err(at(field, "at most 128 bytes"));
                }
            }
        }
        let context = match &ev.context {
            Some(map) => clean_context(map).map_err(|msg| at("context", &msg))?,
            None => None,
        };
        out.push(StoredEvent {
            // 归一化为小写带连字符形式，大小写不同的重试仍按同一 event_id 去重。
            event_id: uuid.to_string(),
            timestamp_ms,
            level: ev.level.as_str(),
            message: ev.message.clone(),
            user_id: ev.user_id.clone(),
            session_id: ev.session_id.clone(),
            context,
        });
    }
    Ok(out)
}

/// 严格 `YYYY-MM-DDTHH:MM:SS.mmmZ`。
fn parse_timestamp(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() != 24 {
        return None;
    }
    for (i, ch) in b.iter().enumerate() {
        let ok = match i {
            4 | 7 => *ch == b'-',
            10 => *ch == b'T',
            13 | 16 => *ch == b':',
            19 => *ch == b'.',
            23 => *ch == b'Z',
            _ => ch.is_ascii_digit(),
        };
        if !ok {
            return None;
        }
    }
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|d| d.timestamp_millis())
}

fn clean_context(map: &Map<String, Value>) -> Result<Option<String>, String> {
    let mut out = Map::new();
    for (k, v) in map {
        let lower = k.to_lowercase();
        if SENSITIVE_KEYS.iter().any(|s| lower.contains(s)) {
            continue;
        }
        if !(v.is_string() || v.is_number() || v.is_boolean()) {
            return Err("values must be string, number or boolean".into());
        }
        out.insert(k.clone(), v.clone());
    }
    if out.len() > MAX_CONTEXT_KEYS {
        return Err(format!("at most {MAX_CONTEXT_KEYS} keys"));
    }
    if out.is_empty() {
        return Ok(None);
    }
    let text = serde_json::to_string(&out).map_err(|_| "not serializable".to_string())?;
    if text.len() > MAX_CONTEXT_BYTES {
        return Err("at most 8 KiB".into());
    }
    Ok(Some(text))
}

/// OPTIONS 预检：按全部项目允许来源的并集放行。
pub async fn preflight(
    State(state): State<SharedState>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let origin = origin_of(&headers).ok_or_else(|| AppError::forbidden("origin required"))?;
    if !state.origins.contains(origin) {
        return Err(AppError::forbidden("origin not allowed"));
    }
    Ok((
        StatusCode::NO_CONTENT,
        [
            (header::ACCESS_CONTROL_ALLOW_METHODS, "POST, OPTIONS"),
            (
                header::ACCESS_CONTROL_ALLOW_HEADERS,
                "Content-Type, Authorization",
            ),
            (header::ACCESS_CONTROL_MAX_AGE, "600"),
        ],
    )
        .into_response())
}

/// /v1/logs 所有响应（含 401/403/429）对合法来源附带 CORS 头，
/// 并暴露 Retry-After 供浏览器 SDK 读取。
pub async fn with_ingest_cors(
    State(state): State<SharedState>,
    req: Request,
    next: Next,
) -> Response {
    let origin = origin_of(req.headers()).map(str::to_owned);
    let mut res = next.run(req).await;
    if let Some(origin) = origin {
        if state.origins.contains(&origin) {
            let h = res.headers_mut();
            if let Ok(v) = HeaderValue::from_str(&origin) {
                h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, v);
            }
            h.insert(header::VARY, HeaderValue::from_static("Origin"));
            h.insert(
                header::ACCESS_CONTROL_EXPOSE_HEADERS,
                HeaderValue::from_static("Retry-After"),
            );
        }
    }
    res
}
