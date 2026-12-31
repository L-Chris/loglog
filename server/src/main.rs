//! loglog-server 入口：加载配置、打开数据库、启动清理任务与 HTTP 服务。

use std::net::SocketAddr;
use std::path::PathBuf;

use loglog_server::{cleanup, config::Config, router, state};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "loglog_server=info,tower_http=warn".into()),
        )
        .init();

    let config_path = std::env::args()
        .nth(1)
        .or_else(|| std::env::var("LOGLOG_CONFIG").ok())
        .unwrap_or_else(|| "config.toml".into());
    let config = match Config::load(&PathBuf::from(&config_path)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("config error: {e}");
            std::process::exit(2);
        }
    };

    if !config.static_dir.join("index.html").exists() {
        tracing::warn!(
            "static dir {} has no index.html; console UI unavailable until web is built",
            config.static_dir.display()
        );
    }

    let listen: SocketAddr = config
        .listen
        .parse()
        .expect("listen must be a socket address");
    let state = match state::build(config).await {
        Ok(s) => s,
        Err(e) => {
            eprintln!("database error: {e}");
            std::process::exit(2);
        }
    };
    cleanup::spawn(state.clone());

    let app = router(state).into_make_service_with_connect_info::<SocketAddr>();
    let listener = tokio::net::TcpListener::bind(listen)
        .await
        .expect("bind failed");
    tracing::info!("loglog listening on {listen}");
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
            tracing::info!("shutting down");
        })
        .await
        .expect("serve failed");
}
