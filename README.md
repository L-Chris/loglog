# Loglog

> [!IMPORTANT]
> **本项目由 Qwen 4 开发**

用户反馈“刚才保存失败了”。开发者选中项目，输入业务用户 ID，找到报错，再点开同一会话，看到报错前后的操作、版本和错误详情。这条排查路径是第一版的验收主线。

服务端（`server/`，Rust + Axum + SQLx SQLite）、控制台（`web/`，TypeScript + React + Vite）与[Web 与 Rust SDK](https://github.com/BasixTech/loglog-sdk)共用本文的[上报协议 v1](#上报协议-v1)与[请求样例](server/tests/fixtures/batch.json)。

## 范围

- 支持多个应用。一个项目对应一个应用，同一项目可接入 Web 和 Rust，按环境区分开发、测试和生产。
- 客户端主动记录结构化日志。首版不自动记录点击、页面内容、网络请求或崩溃，也不做行为分析、告警、链路追踪、会话回放。
- 一名管理员可以查看全部项目。项目、写入凭据和允许的网页来源由部署配置维护，暂不做注册、团队权限和项目管理页面。

## 运行结构

```text
Web SDK / Rust SDK ── POST /v1/logs ────┐
                                        ├─ HTTPS → Nginx Proxy Manager → loglog:8080 → SQLite
管理员浏览器 ──────── / 及 /api/* ───────┘
```

- 后端 Rust、Axum、Tokio、SQLx；前端 TypeScript、React、Vite。开发时 Vite 代理 API，部署时由 Rust 托管 `web/dist` 构建产物（控制台同样要求管理员 Basic 凭据）。一个镜像、一个服务、一个本地持久卷。
- 按单机、每天约 1 万条、每条平均 1 KiB、保留 7 天估算：原始内容约 70 MiB，索引、空闲页和 WAL 另计。SQLite WAL，写入单连接串行提交，查询走独立读池（4 连接）。持续写入排队或需要多实例时再评估 PostgreSQL。
- 首版直接写库，整批一个事务，提交成功才应答。服务端不加消息队列，客户端只做有限缓冲。允许离线或进程退出时丢失日志，不用于计费或审计。

## 快速开始（本地）

需要 Rust 稳定版（开发验证用 1.99）；构建前端需要 Node 24。

```sh
cd loglog/server
cp config.example.toml config.toml   # 按需修改凭据与来源
cargo run -- config.toml             # 默认监听 127.0.0.1:8080
```

用共享样例验证写入与去重（Rust 凭据允许无 Origin）：

```sh
curl -sS http://127.0.0.1:8080/v1/logs \
  -H 'Content-Type: application/json' \
  -H 'Authorization: Bearer demo-rust-write-key-0123456789abcdef' \
  --data-binary @tests/fixtures/batch.json
# 首次 {"accepted":2,"duplicates":0}；重发 {"accepted":0,"duplicates":2}

curl -sS -u admin:change-me-please 'http://127.0.0.1:8080/api/projects'
curl -sS -u admin:change-me-please 'http://127.0.0.1:8080/api/logs?project_id=demo'
```

控制台界面需要先构建前端：在 `loglog/web/` 执行 `npm ci && npm run build`，产物落在 `web/dist`（示例配置的 `static_dir` 指向 `../web/dist`）。未构建时 `/` 返回 404，写入与查询 API 不受影响。

自动化测试（真实 TCP 监听 + reqwest，临时数据库，不依赖外部服务）：

```sh
cd loglog/server
cargo test
```

## 配置

TOML 文件，路径取第一个命令行参数，其次 `LOGLOG_CONFIG`，默认 `config.toml`。完整示例见 [server/config.example.toml](server/config.example.toml)。

| 字段 | 默认 | 说明 |
| --- | --- | --- |
| `listen` | `127.0.0.1:8080` | 监听地址；容器内用 `0.0.0.0:8080` |
| `data_dir` | `./data` | SQLite 目录，容器内挂卷到 `/data` |
| `static_dir` | `./web/dist` | 前端构建产物目录 |
| `retention_days` | `7` | 按服务端接收时间保留天数，至少 1 |
| `trust_proxy` | `false` | 开启后取 `X-Forwarded-For` 最右端 IP（可信单跳代理追加值）；未确认代理可信前保持关闭 |
| `admin.username` / `admin.password` | 必填 | 管理员 Basic 凭据，密码至少 8 字节 |
| `limits.project_batches_per_minute` | `120` | 每项目每分钟写入批次上限，0 表示不限 |
| `limits.ip_batches_per_minute` | `120` | 每来源 IP 每分钟写入批次上限（含无效凭据请求） |
| `limits.cleanup_batch` | `1000` | 清理单条 DELETE 最大行数，至少 1 |
| `[[projects]]` | 必填 | `id`、`name`、`web_write_key`、`rust_write_key`、`allowed_origins` |

环境变量覆盖：`LOGLOG_LISTEN`、`LOGLOG_DATA_DIR`、`LOGLOG_STATIC_DIR`、`LOGLOG_ADMIN_USERNAME`、`LOGLOG_ADMIN_PASSWORD`。管理员凭据建议只经部署秘密注入，不落配置文件。

项目 id 限 `[A-Za-z0-9_-]{1,64}`；写入凭据至少 16 字节且全局唯一；`allowed_origins` 必须是完整 Origin（`scheme://host[:port]`，无路径）。配置了 Web 凭据的项目必须给出允许来源。凭据替换即撤销旧值，重启生效。

## 上报协议 v1

`POST /v1/logs`，请求头为 `Content-Type: application/json` 和 `Authorization: Bearer <write_key>`。请求体见[两套 SDK 共用的请求样例](server/tests/fixtures/batch.json)。服务端通过写入凭据确定项目和平台，拒绝客户端指定项目。每批只包含一个项目、环境和版本。

| 位置 | 字段 | 约定 |
| --- | --- | --- |
| 批次 | `environment`、`release` | 环境必填，最多 32 字节。版本可选，最多 64 字节 |
| 批次 | `events` | 1 至 20 条，整个请求体最多 64 KiB，按 UTF-8 字节数计算 |
| 单条 | `event_id`、`timestamp` | UUID v4，重试沿用原值。发生时间用 RFC 3339 UTC，毫秒精度（严格 `YYYY-MM-DDTHH:MM:SS.mmmZ`） |
| 单条 | `level`、`message` | debug / info / warn / error。消息非空，最多 4 KiB |
| 单条 | `user_id`、`session_id` | 可选的业务标识，各最多 128 字节。匿名用户可只传会话 ID |
| 单条 | `context` | 可选的扁平 JSON 对象，最多 32 个键、8 KiB。值限字符串、数字或布尔值，可用 `stack` 附带已脱敏的错误栈 |

除标为可选的字段外均必填。可选值缺失时省略字段。整批先校验再写入，拒绝未知字段与 JSON 尾随内容。`event_id` 入库前归一化为小写带连字符形式，大小写不同的重试仍去重。凭据只放请求头，禁止写入代理或应用日志。

服务端与 SDK 一致过滤敏感键：键名转小写后做子串匹配，命中 `password`、`authorization`、`cookie`、`token` 即丢弃；键数与大小按过滤后计算。

| 响应 | 处理 |
| --- | --- |
| 200 | 已提交，返回 `{"accepted":2,"duplicates":0}`。同一项目内重复的 event_id 保留首次写入，重复也算投递成功 |
| 400 / 413 | 格式或大小不符，整批拒绝。错误指出字段路径（如 `events[0].message`），不回显原始内容 |
| 401 / 403 | 凭据无效或来源不允许，整批拒绝 |
| 429 / 5xx | 限流或服务异常，SDK 可有限重试。429 返回 `Retry-After` 秒数 |

错误统一为 `{"error":"..."}`。

**隐私和访问边界**

- 每个项目分配独立的 Web 和 Rust 写入凭据，只能追加，支持替换。Web 包和分发给用户的 Rust 程序中的凭据都应视为公开。用户 ID、时间、内容和平台标签都不能作为身份或审计证据。
- Web 跨域预检按全部项目允许来源的并集放行 OPTIONS、POST 和所需请求头，返回匹配来源并设置 `Vary: Origin`。实际 POST 再按凭据核对项目来源：Web 凭据要求 Origin 且必须命中该项目来源，Rust 凭据允许无 Origin。`/v1/logs` 的所有响应（含 401/403/429）对合法来源都附带 CORS 头，并以 `Access-Control-Expose-Headers: Retry-After` 暴露重试等待时间。写入接口不使用 Cookie。按项目和来源 IP 固定窗口限流（进程内计数），代理层另限请求体大小。
- 控制台静态文件及查询 API 由 Rust 统一校验管理员 HTTP Basic 凭据（常量时间比较），仅经 HTTPS 使用。查询接口不开放跨域，响应带 `Cache-Control: no-store`。日志按纯文本显示，不渲染 HTML（前端责任）。
- 只传不含个人信息的业务 ID。自由文本由调用方脱敏。默认不采集完整 URL、请求体、邮箱、手机号或设备指纹。服务端访问日志只记录方法、路径（不含查询参数）、状态与耗时，不记录请求体和认证头。

## 查询 API

均需管理员 Basic 凭据；错误为 `{"error":"..."}`。

- `GET /api/projects` → `{"projects":[{"id":"demo","name":"Demo"}]}`，只含 id 与显示名。
- `GET /api/logs` 必传 `project_id`（未知项目 404），可传 `environment, from, to, level, user_id, session_id, q, cursor`，未知参数 400。
  - `from` / `to`：UTC 毫秒整数，按服务端 `received_at` 过滤，边界包含。
  - `level`：debug / info / warn / error；`q`：消息字面子串（`%`、`_` 不作通配符）。
  - 每页 50 条，按 `(received_at, id)` 倒序；`cursor` 为服务端返回的不透明字符串（base64url 的 `received_at:id`），同毫秒翻页不漏不重。
  - 返回 `{"items":[...],"next_cursor":null或字符串}`。`items` 含全部事件字段：`event_id`、`timestamp`（RFC 3339 毫秒 UTC）、`level`、`message`、`user_id`、`session_id`、`context`（对象），外加 `project_id`、`platform`（web/rust）、`environment`、`release`、`received_at`（UTC 毫秒整数）与自增 `id`。可选字段缺失时为 `null`。
- 手动刷新，暂不做实时推送。

## 存储与清理

一张 `logs` 表：协议字段外增加自增 `id`、`project_id`、`platform`、服务端 `received_at`。时间存 UTC 毫秒，界面按查看者本地时间展示；上下文存过滤后的 JSON 文本。

- 唯一索引 `(project_id, event_id)`，去重限于保留期内。
- 索引：`(project_id, received_at, id)`、`(project_id, environment, received_at, id)`、`(project_id, user_id, received_at, id)`、`(project_id, session_id, received_at, id)`、`(received_at)`。
- 启动即执行一次清理，之后每 24 小时分批删除 `received_at` 超过保留期的记录。客户端时钟偏差不影响保留期。

## 容器与部署

构建上下文为 `loglog/` 目录（`web/` 需含 `package-lock.json`）：

```sh
cd loglog
docker build -f server/Dockerfile -t loglog:local .
```

多阶段构建：`node:24-bookworm-slim` 执行 `npm ci && npm run build`；`rust:1.97.1-bookworm` 编译服务端；运行层 `debian:bookworm-slim`，非 root（uid 10001），数据卷 `/data`，配置挂到 `/etc/loglog/config.toml`。

以下以 `https://logs.example.com` 为例。部署前请替换为自己的域名并配置 HTTPS 证书。

1. `cd loglog/deploy`，复制 `.env.example` 为 `.env` 并填入随机管理员凭据和代理网络名；复制 `../server/config.example.toml` 为 `config.toml`，替换写入凭据、来源与 `listen`（容器内 `0.0.0.0:8080`，`data_dir` `/data`）。
2. `docker compose up -d --build`。Compose 接入由 `LOGLOG_PROXY_NETWORK` 指定的外部代理网络，只在容器网络暴露 `loglog:8080`，不发布宿主端口，数据卷 `loglog-data` 独立存储日志。
3. 复核证书与域名占用后，在 Nginx Proxy Manager 新建代理指向 `loglog:8080` 并强制 HTTPS；代理层限制请求体大小（≤64 KiB）并覆盖 `X-Forwarded-For`。确认代理可信后再开 `trust_proxy`。
4. 验证内网访问限制、跨域上报、重启持久化（`docker compose restart` 后日志仍在）。

外网阶段另设采集域名，默认只转发 `/v1/logs` 的 POST 和 OPTIONS，控制台及读取接口留在内网。公网开放前验证代理真实 IP 信任范围、限流、磁盘配额、凭据撤销和超限处理。客户端通过配置切换地址。

## 验收与限制

自动化测试（`cargo test`，20 项集成 + 1 项单元，真实 TCP 监听 + 临时 SQLite）：共享样例两次提交（2 写入 / 2 重复）、批内去重、大小写 UUID 重试去重、尾随垃圾拒绝、19 类无效批次零写入、64 KiB 超限 413、敏感键过滤、管理员鉴权与写入凭据禁读、项目隔离、Web Origin 规则与预检、错误响应 CORS 与 Retry-After 暴露、项目/IP 限流、同毫秒 120 条翻页不漏不重、组合筛选与字面子串、from/to 边界、保留期分批清理、控制台 Basic 鉴权与 SPA 回退、配置校验。`cargo fmt --check` 与 `cargo clippy --all-targets` 均无告警。

本机实际验收（macOS，Rust 1.99，单实例 SQLite WAL）：

- 7 万条样本压测，各场景重复 40 次：按用户 ID 筛选 p95 2.13 ms，无匹配子串查询 p95 21.47 ms，均优于首屏 p95 < 500 ms 目标。数值受本机硬件与样本分布限定，目标机器上应复核。
- Chromium Web SDK 与 Rust SDK 在同一项目、同一业务用户 ID 下上报，控制台均可查到；会话视图能看到报错前后的操作。
- 进程重启后数据仍在；过期清理按保留期分批删除。
- 临时配置真实启动，curl 验证写入/去重/查询契约；访问日志不含查询参数与认证头。

限制：

- 限流计数在进程内存中，重启清零，多实例不共享；首版单机足够。
- `trust_proxy` 只支持可信单跳代理（取 XFF 最右端）；多级代理需另行设计。
- 镜像构建依赖 `web/` 提供 `package-lock.json`；服务端本身可独立运行与测试。
