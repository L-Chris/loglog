//! 鉴权：管理员 HTTP Basic（控制台与 /api），写入凭据 Bearer（/v1/logs）。
//! 比较使用常量时间实现；凭据不写入日志。

use axum::extract::{Request, State};
use axum::http::{header, HeaderValue};
use axum::middleware::Next;
use axum::response::Response;
use base64::Engine;
use subtle::ConstantTimeEq;

use crate::config::Platform;
use crate::error::AppError;
use crate::state::SharedState;

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        // 长度不同直接失败；仍做一次等长比较以稳定耗时特征。
        let _ = a.ct_eq(a);
        return false;
    }
    a.ct_eq(b).into()
}

pub fn check_basic(state: &SharedState, headers: &axum::http::HeaderMap) -> bool {
    let Some(value) = headers.get(header::AUTHORIZATION) else {
        return false;
    };
    let Ok(value) = value.to_str() else {
        return false;
    };
    let Some(encoded) = value.strip_prefix("Basic ") else {
        return false;
    };
    let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(encoded.trim()) else {
        return false;
    };
    let Ok(decoded) = String::from_utf8(decoded) else {
        return false;
    };
    let Some((user, pass)) = decoded.split_once(':') else {
        return false;
    };
    let user_ok = ct_eq(user.as_bytes(), state.config.admin.username.as_bytes());
    let pass_ok = ct_eq(pass.as_bytes(), state.config.admin.password.as_bytes());
    user_ok & pass_ok
}

/// 按 Bearer 写入凭据找 (项目下标, 平台)。逐项常量时间比较。
pub fn lookup_write_key(
    state: &SharedState,
    headers: &axum::http::HeaderMap,
) -> Option<(usize, Platform)> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let token = value.strip_prefix("Bearer ")?.trim();
    if token.is_empty() {
        return None;
    }
    let mut found = None;
    for (key, idx, platform) in &state.keys {
        if ct_eq(token.as_bytes(), key.as_bytes()) {
            found = Some((*idx, *platform));
        }
    }
    found
}

pub async fn require_admin(
    State(state): State<SharedState>,
    req: Request,
    next: Next,
) -> Result<Response, AppError> {
    if check_basic(&state, req.headers()) {
        Ok(next.run(req).await)
    } else {
        Err(AppError::unauthorized("unauthorized").with_header(
            header::WWW_AUTHENTICATE,
            HeaderValue::from_static("Basic realm=\"loglog\", charset=\"UTF-8\""),
        ))
    }
}
