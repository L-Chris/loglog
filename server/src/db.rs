//! SQLite 存储：写入走单连接池串行提交，查询走独立读池（WAL）。

use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Row, SqlitePool};

pub const PAGE_SIZE: usize = 50;

#[derive(Debug, Clone)]
pub struct StoredEvent {
    pub event_id: String,
    pub timestamp_ms: i64,
    pub level: &'static str,
    pub message: String,
    pub user_id: Option<String>,
    pub session_id: Option<String>,
    /// 已过滤敏感键的上下文 JSON 文本；无上下文为 None。
    pub context: Option<String>,
}

pub async fn open(data_dir: &Path) -> Result<(SqlitePool, SqlitePool), sqlx::Error> {
    tokio::fs::create_dir_all(data_dir).await?;
    let opts = SqliteConnectOptions::new()
        .filename(data_dir.join("loglog.db"))
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .busy_timeout(Duration::from_secs(5))
        .foreign_keys(true);
    let write = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(opts.clone())
        .await?;
    sqlx::migrate!("./migrations").run(&write).await?;
    let read = SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(opts)
        .await?;
    Ok((write, read))
}

/// 整批一个事务写入。返回 (accepted, duplicates)。
/// 同项目重复 event_id 保留首次写入（INSERT OR IGNORE）。
pub async fn insert_batch(
    write: &SqlitePool,
    project_id: &str,
    platform: &str,
    environment: &str,
    release: Option<&str>,
    received_at: i64,
    events: &[StoredEvent],
) -> Result<(u64, u64), sqlx::Error> {
    let mut tx = write.begin().await?;
    let mut accepted = 0u64;
    for ev in events {
        let res = sqlx::query(
            "INSERT OR IGNORE INTO logs \
             (project_id, platform, environment, release, event_id, timestamp_ms, received_at, \
              level, message, user_id, session_id, context) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(project_id)
        .bind(platform)
        .bind(environment)
        .bind(release)
        .bind(&ev.event_id)
        .bind(ev.timestamp_ms)
        .bind(received_at)
        .bind(ev.level)
        .bind(&ev.message)
        .bind(&ev.user_id)
        .bind(&ev.session_id)
        .bind(&ev.context)
        .execute(&mut *tx)
        .await?;
        accepted += res.rows_affected();
    }
    tx.commit().await?;
    Ok((accepted, events.len() as u64 - accepted))
}

#[derive(Debug, Default, Clone)]
pub struct LogQuery {
    pub project_id: String,
    pub environment: Option<String>,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub level: Option<String>,
    pub user_id: Option<String>,
    pub session_id: Option<String>,
    pub q: Option<String>,
    /// (received_at, id) 游标，取严格更旧的一页。
    pub cursor: Option<(i64, i64)>,
}

/// 按 (received_at, id) 倒序取一页；多取一条判断是否还有下一页。
/// 返回 (items, next_cursor)。
pub async fn query_logs(
    read: &SqlitePool,
    q: &LogQuery,
) -> Result<(Vec<Value>, Option<(i64, i64)>), sqlx::Error> {
    let mut qb = sqlx::QueryBuilder::new(
        "SELECT id, project_id, platform, environment, release, event_id, timestamp_ms, \
         received_at, level, message, user_id, session_id, context FROM logs WHERE project_id = ",
    );
    qb.push_bind(&q.project_id);
    if let Some(v) = &q.environment {
        qb.push(" AND environment = ").push_bind(v);
    }
    if let Some(v) = q.from {
        qb.push(" AND received_at >= ").push_bind(v);
    }
    if let Some(v) = q.to {
        qb.push(" AND received_at <= ").push_bind(v);
    }
    if let Some(v) = &q.level {
        qb.push(" AND level = ").push_bind(v);
    }
    if let Some(v) = &q.user_id {
        qb.push(" AND user_id = ").push_bind(v);
    }
    if let Some(v) = &q.session_id {
        qb.push(" AND session_id = ").push_bind(v);
    }
    if let Some(v) = &q.q {
        // instr 为字面子串匹配，% 与 _ 不作通配符。
        qb.push(" AND instr(message, ").push_bind(v).push(") > 0");
    }
    if let Some((ts, id)) = q.cursor {
        qb.push(" AND (received_at < ")
            .push_bind(ts)
            .push(" OR (received_at = ")
            .push_bind(ts)
            .push(" AND id < ")
            .push_bind(id)
            .push("))");
    }
    qb.push(" ORDER BY received_at DESC, id DESC LIMIT ")
        .push_bind(PAGE_SIZE as i64 + 1);

    let rows = qb.build().fetch_all(read).await?;
    let has_next = rows.len() > PAGE_SIZE;
    let rows = if has_next {
        &rows[..PAGE_SIZE]
    } else {
        &rows[..]
    };
    let items = rows.iter().map(row_to_item).collect::<Vec<_>>();
    let next_cursor = if has_next {
        let last = rows.last().unwrap();
        Some((last.get::<i64, _>("received_at"), last.get::<i64, _>("id")))
    } else {
        None
    };
    Ok((items, next_cursor))
}

fn row_to_item(row: &sqlx::sqlite::SqliteRow) -> Value {
    let timestamp_ms: i64 = row.get("timestamp_ms");
    let context: Option<String> = row.get("context");
    json!({
        "id": row.get::<i64, _>("id"),
        "project_id": row.get::<String, _>("project_id"),
        "platform": row.get::<String, _>("platform"),
        "environment": row.get::<String, _>("environment"),
        "release": row.get::<Option<String>, _>("release"),
        "event_id": row.get::<String, _>("event_id"),
        "timestamp": format_rfc3339_ms(timestamp_ms),
        "received_at": row.get::<i64, _>("received_at"),
        "level": row.get::<String, _>("level"),
        "message": row.get::<String, _>("message"),
        "user_id": row.get::<Option<String>, _>("user_id"),
        "session_id": row.get::<Option<String>, _>("session_id"),
        "context": context.map(|s| serde_json::from_str::<Value>(&s).unwrap_or(Value::Null)),
    })
}

/// UTC 毫秒 -> RFC 3339 毫秒精度（Z 结尾）。
pub fn format_rfc3339_ms(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .expect("timestamp out of range")
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub async fn count_logs(read: &SqlitePool, project_id: &str) -> Result<i64, sqlx::Error> {
    let row = sqlx::query("SELECT COUNT(*) AS n FROM logs WHERE project_id = ?")
        .bind(project_id)
        .fetch_one(read)
        .await?;
    Ok(row.get("n"))
}
