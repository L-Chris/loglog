//! Loglog MVP 服务端库：路由组装与访问日志。
//! 访问日志只记录方法、路径（不含查询参数）、状态与耗时；不记录请求头和请求体。

pub mod api;
pub mod auth;
pub mod cleanup;
pub mod config;
pub mod db;
pub mod error;
pub mod ingest;
pub mod ratelimit;
pub mod state;

use axum::extract::Request;
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use tower_http::services::{ServeDir, ServeFile};

use state::SharedState;

pub fn router(state: SharedState) -> Router {
    let ingest = Router::new()
        .route(
            "/v1/logs",
            post(ingest::post_logs).options(ingest::preflight),
        )
        .layer(middleware::from_fn_with_state(
            state.clone(),
            ingest::with_ingest_cors,
        ));

    let api = Router::new()
        .route("/projects", get(api::projects))
        .route("/logs", get(api::logs))
        .layer(middleware::from_fn(api::no_store))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_admin,
        ));

    // 控制台静态文件同样要求管理员 Basic 凭据；SPA 回退到 index.html。
    // 用 fallback 而非 not_found_service：后者会把回退响应强制为 404。
    let index = state.config.static_dir.join("index.html");
    let static_dir = ServeDir::new(&state.config.static_dir).fallback(ServeFile::new(index));
    let console = Router::new()
        .fallback_service(static_dir)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_admin,
        ));

    Router::new()
        .merge(ingest)
        .nest("/api", api)
        .fallback_service(console)
        .layer(middleware::from_fn(access_log))
        .with_state(state)
}

async fn access_log(req: Request, next: Next) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_owned();
    let start = std::time::Instant::now();
    let res = next.run(req).await;
    tracing::info!(
        method = %method,
        path = %path,
        status = res.status().as_u16(),
        ms = start.elapsed().as_millis() as u64,
    );
    res
}
