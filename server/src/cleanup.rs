//! 过期清理：启动即执行一次，之后每 24 小时分批删除超过保留期的记录。
//! 以服务端 received_at 为准，客户端时钟偏差不影响保留期。

use std::time::Duration;

use sqlx::SqlitePool;

use crate::state::SharedState;

pub async fn run_once(write: &SqlitePool, cutoff_ms: i64, batch: u32) -> Result<u64, sqlx::Error> {
    let batch = batch.max(1); // 防御：0 会导致 LIMIT 0 的死循环
    let mut total = 0u64;
    loop {
        let res = sqlx::query(
            "DELETE FROM logs WHERE id IN (SELECT id FROM logs WHERE received_at < ? LIMIT ?)",
        )
        .bind(cutoff_ms)
        .bind(batch as i64)
        .execute(write)
        .await?;
        let n = res.rows_affected();
        total += n;
        if n < batch as u64 {
            break;
        }
    }
    Ok(total)
}

pub fn spawn(state: SharedState) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(24 * 3600));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            let cutoff = chrono::Utc::now().timestamp_millis()
                - state.config.retention_days as i64 * 86_400_000;
            match run_once(&state.write, cutoff, state.config.limits.cleanup_batch).await {
                Ok(0) => {}
                Ok(n) => tracing::info!("retention cleanup deleted {n} rows"),
                Err(e) => tracing::error!("retention cleanup failed: {e}"),
            }
        }
    });
}
