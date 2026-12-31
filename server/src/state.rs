//! 应用共享状态。

use std::collections::HashSet;
use std::sync::Arc;

use sqlx::SqlitePool;

use crate::config::{Config, Platform};
use crate::ratelimit::RateLimiter;

pub struct AppState {
    pub config: Config,
    pub write: SqlitePool,
    pub read: SqlitePool,
    pub keys: Vec<(String, usize, Platform)>,
    pub origins: HashSet<String>,
    pub limiter: RateLimiter,
}

pub type SharedState = Arc<AppState>;

pub async fn build(config: Config) -> Result<SharedState, sqlx::Error> {
    let (write, read) = crate::db::open(&config.data_dir).await?;
    let keys = config.key_index();
    let origins = config.origin_union();
    Ok(Arc::new(AppState {
        config,
        write,
        read,
        keys,
        origins,
        limiter: RateLimiter::default(),
    }))
}
