//! 端到端验收测试：真实 TCP 监听 + reqwest。
//! 覆盖共享样例去重、无效批次零写入、鉴权、项目隔离、CORS、限流、
//! 同毫秒翻页、筛选、清理与控制台静态服务。

use std::net::SocketAddr;
use std::path::Path;

use loglog_server::config::{AdminConfig, Config, Limits, ProjectConfig};
use loglog_server::state::SharedState;
use loglog_server::{cleanup, db, router, state};
use reqwest::StatusCode;
use serde_json::{json, Value};
use tempfile::TempDir;

const WEB_KEY: &str = "demo-web-write-key-0123456789abcdef";
const RUST_KEY: &str = "demo-rust-write-key-0123456789abcdef";
const OTHER_RUST_KEY: &str = "other-rust-write-key-0123456789abcdef";
const ORIGIN: &str = "http://localhost:5173";
const ADMIN_USER: &str = "admin";
const ADMIN_PASS: &str = "password123";

struct TestApp {
    url: String,
    state: SharedState,
    client: reqwest::Client,
    _dir: TempDir,
}

fn test_config(dir: &Path) -> Config {
    Config {
        listen: "127.0.0.1:0".into(),
        data_dir: dir.join("data"),
        static_dir: dir.join("static"),
        admin: AdminConfig {
            username: ADMIN_USER.into(),
            password: ADMIN_PASS.into(),
        },
        retention_days: 7,
        limits: Limits::default(),
        trust_proxy: false,
        projects: vec![
            ProjectConfig {
                id: "demo".into(),
                name: "Demo".into(),
                web_write_key: Some(WEB_KEY.into()),
                rust_write_key: Some(RUST_KEY.into()),
                allowed_origins: vec![ORIGIN.into()],
            },
            ProjectConfig {
                id: "other".into(),
                name: "Other".into(),
                web_write_key: None,
                rust_write_key: Some(OTHER_RUST_KEY.into()),
                allowed_origins: vec![],
            },
        ],
    }
}

async fn spawn() -> TestApp {
    let dir = TempDir::new().unwrap();
    let config = test_config(dir.path());
    spawn_with_keep(config, dir).await
}

async fn spawn_with_keep(config: Config, dir: TempDir) -> TestApp {
    let state = state::build(config).await.unwrap();
    let app = router(state.clone()).into_make_service_with_connect_info::<SocketAddr>();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    TestApp {
        url: format!("http://{addr}"),
        state,
        client: reqwest::Client::new(),
        _dir: dir,
    }
}

fn sample() -> Value {
    serde_json::from_str(include_str!("fixtures/batch.json")).unwrap()
}

async fn post(app: &TestApp, key: &str, origin: Option<&str>, body: &Value) -> reqwest::Response {
    post_raw(
        app,
        key,
        origin,
        serde_json::to_vec(body).unwrap(),
        "application/json",
    )
    .await
}

async fn post_raw(
    app: &TestApp,
    key: &str,
    origin: Option<&str>,
    bytes: Vec<u8>,
    content_type: &str,
) -> reqwest::Response {
    let mut req = app
        .client
        .post(format!("{}/v1/logs", app.url))
        .header("Authorization", format!("Bearer {key}"))
        .header("Content-Type", content_type)
        .body(bytes);
    if let Some(o) = origin {
        req = req.header("Origin", o);
    }
    req.send().await.unwrap()
}

async fn get_json(app: &TestApp, path: &str) -> reqwest::Response {
    app.client
        .get(format!("{}{path}", app.url))
        .basic_auth(ADMIN_USER, Some(ADMIN_PASS))
        .send()
        .await
        .unwrap()
}

async fn logs(app: &TestApp, query: &str) -> Value {
    let res = get_json(app, &format!("/api/logs?{query}")).await;
    assert_eq!(res.status(), StatusCode::OK);
    res.json().await.unwrap()
}

async fn count(app: &TestApp, project: &str) -> i64 {
    db::count_logs(&app.state.read, project).await.unwrap()
}

fn event(i: usize) -> Value {
    json!({
        "event_id": uuid::Uuid::new_v4().to_string(),
        "timestamp": "2026-12-30T10:00:00.000Z",
        "level": "info",
        "message": format!("event {i}"),
    })
}

// ---------- 写入与去重 ----------

#[tokio::test]
async fn sample_roundtrip_and_dedup() {
    let app = spawn().await;
    let res = post(&app, RUST_KEY, None, &sample()).await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.json::<Value>().await.unwrap(),
        json!({"accepted": 2, "duplicates": 0})
    );
    let res = post(&app, RUST_KEY, None, &sample()).await;
    assert_eq!(
        res.json::<Value>().await.unwrap(),
        json!({"accepted": 0, "duplicates": 2})
    );

    let body = logs(&app, "project_id=demo").await;
    let items = body["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert!(body["next_cursor"].is_null());
    // 同一 received_at 内按 id 倒序：后写入的 error 在前。
    assert_eq!(items[0]["level"], "error");
    assert_eq!(items[0]["message"], "保存草稿超时");
    assert_eq!(items[0]["timestamp"], "2026-12-30T10:00:03.021Z");
    assert_eq!(items[0]["event_id"], "9f2ad8aa-8584-47fd-97cd-a215db429e02");
    assert_eq!(items[0]["project_id"], "demo");
    assert_eq!(items[0]["platform"], "rust");
    assert_eq!(items[0]["environment"], "production");
    assert_eq!(items[0]["release"], "1.0.0");
    assert_eq!(items[0]["user_id"], "u_42");
    assert_eq!(items[0]["session_id"], "s_71");
    assert_eq!(items[0]["context"]["elapsed_ms"], 3021);
    assert!(items[0]["received_at"].is_i64());
    assert_eq!(items[1]["context"], json!({"action": "draft.save"}));
}

#[tokio::test]
async fn uppercase_uuid_retry_dedup() {
    let app = spawn().await;
    post(&app, RUST_KEY, None, &sample()).await;
    let mut upper = sample();
    for ev in upper["events"].as_array_mut().unwrap() {
        ev["event_id"] = json!(ev["event_id"].as_str().unwrap().to_uppercase());
    }
    let res = post(&app, RUST_KEY, None, &upper).await;
    assert_eq!(
        res.json::<Value>().await.unwrap(),
        json!({"accepted": 0, "duplicates": 2})
    );
    assert_eq!(count(&app, "demo").await, 2);
}

#[tokio::test]
async fn duplicate_within_batch() {
    let app = spawn().await;
    let mut body = sample();
    body["events"][1]["event_id"] = body["events"][0]["event_id"].clone();
    let res = post(&app, RUST_KEY, None, &body).await;
    assert_eq!(
        res.json::<Value>().await.unwrap(),
        json!({"accepted": 1, "duplicates": 1})
    );
}

#[tokio::test]
async fn trailing_garbage_rejected() {
    let app = spawn().await;
    let mut bytes = serde_json::to_vec(&sample()).unwrap();
    bytes.extend_from_slice(b" {}");
    let res = post_raw(&app, RUST_KEY, None, bytes, "application/json").await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(count(&app, "demo").await, 0);
}

// ---------- 无效批次零写入 ----------

#[tokio::test]
async fn invalid_batches_zero_writes() {
    let app = spawn().await;
    let mut cases: Vec<(String, Value)> = Vec::new();

    let mut b = sample();
    b["extra"] = json!(1);
    cases.push(("unknown top field".into(), b));

    let mut b = sample();
    b["events"][0]["extra"] = json!(1);
    cases.push(("unknown event field".into(), b));

    let mut b = sample();
    b["events"][0]["event_id"] = json!("3477d89e-2877-1f23-ac52-d8b1dca62bc4"); // v1
    cases.push(("uuid v1".into(), b));

    let mut b = sample();
    b["events"][0]["event_id"] = json!("not-a-uuid");
    cases.push(("bad uuid".into(), b));

    let mut b = sample();
    b["events"][0]["timestamp"] = json!("2026-12-30T10:00:00Z");
    cases.push(("timestamp without ms".into(), b));

    let mut b = sample();
    b["events"][0]["timestamp"] = json!("2026-12-30T10:00:00.000+00:00");
    cases.push(("timestamp offset".into(), b));

    let mut b = sample();
    b["events"][0]["message"] = json!("");
    cases.push(("empty message".into(), b));

    let mut b = sample();
    b["events"][0]["message"] = json!("x".repeat(4097));
    cases.push(("message too long".into(), b));

    let mut b = sample();
    b["events"] = json!((0..21).map(event).collect::<Vec<_>>());
    cases.push(("21 events".into(), b));

    let mut b = sample();
    b["events"] = json!([]);
    cases.push(("0 events".into(), b));

    let mut b = sample();
    b["environment"] = json!("e".repeat(33));
    cases.push(("environment too long".into(), b));

    let mut b = sample();
    b.as_object_mut().unwrap().remove("environment");
    cases.push(("missing environment".into(), b));

    let mut b = sample();
    b["release"] = json!("r".repeat(65));
    cases.push(("release too long".into(), b));

    let mut b = sample();
    b["events"][0]["user_id"] = json!("u".repeat(129));
    cases.push(("user_id too long".into(), b));

    let mut b = sample();
    b["events"][0]["level"] = json!("trace");
    cases.push(("bad level".into(), b));

    let mut b = sample();
    b["events"][0]["context"] = json!({"nested": {"a": 1}});
    cases.push(("nested context".into(), b));

    let mut b = sample();
    b["events"][0]["context"] = json!({"arr": [1, 2]});
    cases.push(("array context value".into(), b));

    let mut b = sample();
    let mut ctx = serde_json::Map::new();
    for i in 0..33 {
        ctx.insert(format!("k{i}"), json!(1));
    }
    b["events"][0]["context"] = Value::Object(ctx);
    cases.push(("33 context keys".into(), b));

    let mut b = sample();
    b["events"][0]["context"] = json!({"big": "x".repeat(9000)});
    cases.push(("context too large".into(), b));

    for (name, body) in cases {
        let res = post(&app, RUST_KEY, None, &body).await;
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "case: {name}");
        let err: Value = res.json().await.unwrap();
        assert!(err["error"].is_string(), "case: {name}");
        assert_eq!(count(&app, "demo").await, 0, "case: {name}");
    }

    // 超过 64 KiB -> 413。
    let res = post_raw(&app, RUST_KEY, None, vec![b'a'; 70_000], "application/json").await;
    assert_eq!(res.status(), StatusCode::PAYLOAD_TOO_LARGE);
    // 错误 Content-Type -> 400。
    let res = post_raw(
        &app,
        RUST_KEY,
        None,
        serde_json::to_vec(&sample()).unwrap(),
        "text/plain",
    )
    .await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(count(&app, "demo").await, 0);
}

#[tokio::test]
async fn sensitive_keys_filtered() {
    let app = spawn().await;
    let mut b = sample();
    b["events"][0]["context"] = json!({
        "Password": "x",
        "AUTHORIZATION": "y",
        "cookie": "z",
        "api_token": "t",
        "action": "ok"
    });
    let res = post(&app, RUST_KEY, None, &b).await;
    assert_eq!(res.status(), StatusCode::OK);
    let body = logs(&app, "project_id=demo").await;
    let item = body["items"].as_array().unwrap().last().unwrap();
    assert_eq!(item["context"], json!({"action": "ok"}));
}

// ---------- 鉴权与项目隔离 ----------

#[tokio::test]
async fn admin_auth_and_no_store() {
    let app = spawn().await;
    let res = app
        .client
        .get(format!("{}/api/projects", app.url))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    assert!(res.headers().contains_key("www-authenticate"));

    let res = app
        .client
        .get(format!("{}/api/projects", app.url))
        .basic_auth(ADMIN_USER, Some("wrong-password"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    // 写入凭据不能读取。
    let res = app
        .client
        .get(format!("{}/api/projects", app.url))
        .header("Authorization", format!("Bearer {RUST_KEY}"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    let res = get_json(&app, "/api/projects").await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()["cache-control"], "no-store");
    assert!(!res.headers().contains_key("access-control-allow-origin"));
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["projects"][0], json!({"id": "demo", "name": "Demo"}));
}

#[tokio::test]
async fn project_isolation() {
    let app = spawn().await;
    let b = sample();
    assert_eq!(
        post(&app, RUST_KEY, None, &b).await.status(),
        StatusCode::OK
    );
    assert_eq!(
        post(&app, OTHER_RUST_KEY, None, &b).await.status(),
        StatusCode::OK
    );
    let demo = logs(&app, "project_id=demo").await;
    let other = logs(&app, "project_id=other").await;
    assert_eq!(demo["items"].as_array().unwrap().len(), 2);
    assert_eq!(other["items"].as_array().unwrap().len(), 2);
    for item in demo["items"].as_array().unwrap() {
        assert_eq!(item["project_id"], "demo");
    }
    for item in other["items"].as_array().unwrap() {
        assert_eq!(item["project_id"], "other");
    }
    // 同 event_id 跨项目不互相去重。
    assert_eq!(count(&app, "demo").await, 2);
    assert_eq!(count(&app, "other").await, 2);
}

#[tokio::test]
async fn invalid_write_key() {
    let app = spawn().await;
    let res = post(&app, "no-such-key-0123456789abcdef", None, &sample()).await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    let res = app
        .client
        .post(format!("{}/v1/logs", app.url))
        .header("Content-Type", "application/json")
        .body(serde_json::to_vec(&sample()).unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(count(&app, "demo").await, 0);
}

// ---------- CORS ----------

#[tokio::test]
async fn web_origin_rules() {
    let app = spawn().await;
    // Web 凭据必须带 Origin。
    let res = post(&app, WEB_KEY, None, &sample()).await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    // 来源不在项目允许列表。
    let res = post(&app, WEB_KEY, Some("https://evil.example.com"), &sample()).await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    // 其他项目的合法来源也不行。
    let res = post(&app, WEB_KEY, Some("https://app.example.com"), &sample()).await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let res = post(&app, WEB_KEY, Some(ORIGIN), &sample()).await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()["access-control-allow-origin"], ORIGIN);
    assert_eq!(res.headers()["vary"], "Origin");
    assert_eq!(
        res.headers()["access-control-expose-headers"],
        "Retry-After"
    );
    let body = logs(&app, "project_id=demo").await;
    assert_eq!(body["items"][0]["platform"], "web");
    // Rust 凭据允许无 Origin。
    assert_eq!(
        post(&app, RUST_KEY, None, &sample()).await.status(),
        StatusCode::OK
    );
}

#[tokio::test]
async fn preflight() {
    let app = spawn().await;
    let res = app
        .client
        .request(reqwest::Method::OPTIONS, format!("{}/v1/logs", app.url))
        .header("Origin", ORIGIN)
        .header("Access-Control-Request-Method", "POST")
        .header(
            "Access-Control-Request-Headers",
            "content-type, authorization",
        )
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(res.headers()["access-control-allow-origin"], ORIGIN);
    assert_eq!(
        res.headers()["access-control-allow-methods"],
        "POST, OPTIONS"
    );
    assert!(res.headers()["access-control-allow-headers"]
        .to_str()
        .unwrap()
        .contains("Authorization"));
    assert_eq!(res.headers()["vary"], "Origin");

    let res = app
        .client
        .request(reqwest::Method::OPTIONS, format!("{}/v1/logs", app.url))
        .header("Origin", "https://evil.example.com")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    assert!(!res.headers().contains_key("access-control-allow-origin"));
}

#[tokio::test]
async fn cors_headers_on_error_responses() {
    let app = spawn().await;
    // 401 也带 CORS，浏览器 SDK 才能读到错误。
    let res = post(&app, "bad-key-0123456789abcdef", Some(ORIGIN), &sample()).await;
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(res.headers()["access-control-allow-origin"], ORIGIN);
    assert_eq!(
        res.headers()["access-control-expose-headers"],
        "Retry-After"
    );
}

// ---------- 限流 ----------

#[tokio::test]
async fn ip_rate_limit_with_retry_after() {
    let dir = TempDir::new().unwrap();
    let mut config = test_config(dir.path());
    config.limits.ip_batches_per_minute = 3;
    let app = spawn_with_keep(config, dir).await;
    for _ in 0..3 {
        assert_eq!(
            post(&app, RUST_KEY, None, &sample()).await.status(),
            StatusCode::OK
        );
    }
    let res = post(&app, RUST_KEY, Some(ORIGIN), &sample()).await;
    assert_eq!(res.status(), StatusCode::TOO_MANY_REQUESTS);
    let retry: u64 = res.headers()["retry-after"]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=60).contains(&retry));
    // 合法来源的 429 也带 CORS 与暴露头。
    assert_eq!(res.headers()["access-control-allow-origin"], ORIGIN);
    assert_eq!(
        res.headers()["access-control-expose-headers"],
        "Retry-After"
    );
}

#[tokio::test]
async fn project_rate_limit() {
    let dir = TempDir::new().unwrap();
    let mut config = test_config(dir.path());
    config.limits.project_batches_per_minute = 2;
    let app = spawn_with_keep(config, dir).await;
    assert_eq!(
        post(&app, RUST_KEY, None, &sample()).await.status(),
        StatusCode::OK
    );
    assert_eq!(
        post(&app, RUST_KEY, None, &sample()).await.status(),
        StatusCode::OK
    );
    assert_eq!(
        post(&app, RUST_KEY, None, &sample()).await.status(),
        StatusCode::TOO_MANY_REQUESTS
    );
    // 其他项目不受影响。
    assert_eq!(
        post(&app, OTHER_RUST_KEY, None, &sample()).await.status(),
        StatusCode::OK
    );
}

// ---------- 翻页与筛选 ----------

async fn seed_direct(app: &TestApp, n: usize, received_at: i64) {
    let events: Vec<db::StoredEvent> = (0..n)
        .map(|i| db::StoredEvent {
            event_id: uuid::Uuid::new_v4().to_string(),
            timestamp_ms: 1_767_088_800_000,
            level: "info",
            message: format!("event {i}"),
            user_id: Some("u_42".into()),
            session_id: Some("s_71".into()),
            context: None,
        })
        .collect();
    db::insert_batch(
        &app.state.write,
        "demo",
        "rust",
        "production",
        Some("1.0.0"),
        received_at,
        &events,
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn pagination_same_millisecond_no_gap_no_dup() {
    let app = spawn().await;
    seed_direct(&app, 120, 1_767_088_800_000).await;
    let mut seen: Vec<(i64, i64)> = Vec::new();
    let mut cursor: Option<String> = None;
    let mut pages = 0;
    loop {
        let query = match &cursor {
            Some(c) => format!("project_id=demo&cursor={c}"),
            None => "project_id=demo".to_string(),
        };
        let body = logs(&app, &query).await;
        let items = body["items"].as_array().unwrap();
        pages += 1;
        for item in items {
            seen.push((
                item["received_at"].as_i64().unwrap(),
                item["id"].as_i64().unwrap(),
            ));
        }
        match body["next_cursor"].as_str() {
            Some(c) => cursor = Some(c.to_string()),
            None => break,
        }
        assert!(pages < 10, "pagination did not terminate");
    }
    assert_eq!(pages, 3); // 50 + 50 + 20
    assert_eq!(seen.len(), 120);
    let unique: std::collections::HashSet<_> = seen.iter().collect();
    assert_eq!(unique.len(), 120);
    // 严格 (received_at, id) 倒序。
    for w in seen.windows(2) {
        assert!(w[0] > w[1]);
    }
}

#[tokio::test]
async fn filters() {
    let app = spawn().await;
    let mut b = sample();
    b["events"][0]["message"] = json!("保存失败 100%");
    b["events"][1]["message"] = json!("保存失败");
    post(&app, RUST_KEY, None, &b).await;

    let mut b2 = sample();
    b2["environment"] = json!("staging");
    b2["events"][0]["event_id"] = json!(uuid::Uuid::new_v4().to_string());
    b2["events"][1]["event_id"] = json!(uuid::Uuid::new_v4().to_string());
    b2["events"][0]["user_id"] = json!("u_99");
    b2["events"][1]["user_id"] = json!("u_99");
    b2["events"][0]["session_id"] = json!("s_99");
    b2["events"][1]["session_id"] = json!("s_99");
    b2["events"][0]["level"] = json!("warn");
    b2["events"][1]["level"] = json!("warn");
    post(&app, RUST_KEY, None, &b2).await;

    assert_eq!(
        logs(&app, "project_id=demo&level=error").await["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        logs(&app, "project_id=demo&user_id=u_99").await["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        logs(&app, "project_id=demo&session_id=s_71").await["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        logs(&app, "project_id=demo&environment=staging").await["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    // 字面子串：% 不作通配符。
    assert_eq!(
        logs(&app, "project_id=demo&q=100%25").await["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        logs(&app, "project_id=demo&q=%25").await["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        logs(&app, "project_id=demo&q=不存在").await["items"]
            .as_array()
            .unwrap()
            .len(),
        0
    );

    // from/to 按 received_at 毫秒，边界包含。两批写入可能落在不同毫秒。
    let all = logs(&app, "project_id=demo").await;
    let stamps: Vec<i64> = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["received_at"].as_i64().unwrap())
        .collect();
    let lo = *stamps.iter().min().unwrap();
    let hi = *stamps.iter().max().unwrap();
    assert_eq!(
        logs(&app, &format!("project_id=demo&from={lo}&to={hi}")).await["items"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(
        logs(&app, &format!("project_id=demo&from={}", hi + 1)).await["items"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
}

#[tokio::test]
async fn query_parameter_errors() {
    let app = spawn().await;
    for (query, status) in [
        ("", StatusCode::BAD_REQUEST),
        ("project_id=nope", StatusCode::NOT_FOUND),
        ("project_id=demo&from=abc", StatusCode::BAD_REQUEST),
        ("project_id=demo&to=1.5", StatusCode::BAD_REQUEST),
        ("project_id=demo&level=trace", StatusCode::BAD_REQUEST),
        ("project_id=demo&cursor=!!!", StatusCode::BAD_REQUEST),
        ("project_id=demo&bogus=1", StatusCode::BAD_REQUEST),
    ] {
        let res = get_json(&app, &format!("/api/logs?{query}")).await;
        assert_eq!(res.status(), status, "query: {query}");
        let body: Value = res.json().await.unwrap();
        assert!(body["error"].is_string());
    }
}

// ---------- 清理 ----------

#[tokio::test]
async fn retention_cleanup() {
    let app = spawn().await;
    let now = chrono::Utc::now().timestamp_millis();
    seed_direct(&app, 5, now - 8 * 86_400_000).await; // 过期
    post(&app, RUST_KEY, None, &sample()).await; // 新写入
    let cutoff = now - 7 * 86_400_000;
    let deleted = cleanup::run_once(&app.state.write, cutoff, 2)
        .await
        .unwrap();
    assert_eq!(deleted, 5); // batch=2 也能分批删完
    assert_eq!(count(&app, "demo").await, 2);
}

// ---------- 控制台静态服务 ----------

#[tokio::test]
async fn console_requires_admin_and_serves_spa() {
    let dir = TempDir::new().unwrap();
    let config = test_config(dir.path());
    std::fs::create_dir_all(config.static_dir.clone()).unwrap();
    std::fs::write(config.static_dir.join("index.html"), "<html>console</html>").unwrap();
    let app = spawn_with_keep(config, dir).await;

    let res = app
        .client
        .get(format!("{}/", app.url))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    let res = get_json(&app, "/").await;
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res.text().await.unwrap().contains("console"));

    // SPA 路由回退到 index.html。
    let res = get_json(&app, "/some/client/route").await;
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res.text().await.unwrap().contains("console"));
}

// ---------- 配置校验 ----------

#[test]
fn config_validation() {
    let dir = TempDir::new().unwrap();
    let mut c = test_config(dir.path());
    assert!(c.validate().is_ok());

    let mut bad = c.clone();
    bad.projects[1].rust_write_key = bad.projects[0].rust_write_key.clone();
    assert!(bad.validate().is_err());

    let mut bad = c.clone();
    bad.projects[0].allowed_origins = vec!["http://localhost:5173/path".into()];
    assert!(bad.validate().is_err());

    let mut bad = c.clone();
    bad.admin.password = "short".into();
    assert!(bad.validate().is_err());

    let mut bad = c.clone();
    bad.limits.cleanup_batch = 0;
    assert!(bad.validate().is_err());

    c.projects[0].web_write_key = None;
    c.projects[0].allowed_origins.clear();
    assert!(c.validate().is_ok());
}
