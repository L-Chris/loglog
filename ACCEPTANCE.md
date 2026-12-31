# Loglog MVP 内网验收

2026-12-30（美国太平洋时间）通过。验收环境为本机 macOS、Docker Compose、Nginx Proxy Manager 与 Chromium。测试项目为 Demo。

## 自动化测试

| 目录 | 通过数 | 复测命令 |
| --- | ---: | --- |
| `loglog/server` | 21 | `cargo test --locked` |
| `loglog/web` | 40 | `npm ci && npm run build && npm test` |
| `loglog-sdk/js` | 42 | `npm ci && npm run typecheck && npm run build && npm test` |
| `loglog-sdk/rust` | 35 | `cargo test --locked` |

共 138 项通过。两个 Rust 项目均通过 `cargo fmt --check` 和 `cargo clippy --locked --all-targets -- -D warnings`。前端及 JS SDK 使用 Node 24。

## 现场复测

1. 内网 HTTP 请求应跳转至 HTTPS。无凭据访问首页或使用写入 Key 读取项目列表均返回 401。管理员账号和密码位于部署主机的 `deploy/.env`。写入 Key 和网页来源白名单位于 `deploy/config.toml`。两份文件都不应提交。
2. 用允许的来源运行 [Web 示例](https://github.com/BasixTech/loglog-sdk#浏览器-js)，发送同一会话的一条 info 和一条 error。用 [Rust 客户端](https://github.com/BasixTech/loglog-sdk/tree/main/rust) 对同一用户、不同会话发送一条 info。实测 Web 送达 2 条，Rust 送达 1 条，均无丢弃或积压。
3. 选择 Demo 并按用户筛选，应同时看到 Web 和 Rust。再限定 ERROR，打开详情，点击“查看会话”。实测显示 Web 的两条操作，另一会话的 Rust 事件未混入。消息中的 HTML 标签按原文显示。桌面和 390px 窄屏均检查过。
4. 重复提交同一批次，首次写入 2 条，第二次重复 2 条。畸形批次整批拒收，越界请求返回 413。敏感字段未进入查询结果。合法来源通过跨域预检，非法来源无法使用 Web 凭据上报。
5. 执行 `docker compose restart loglog` 后重新查询，已写入的 5 条验收记录仍在。记录将随默认 7 天保留策略清理。代理访问日志在本次验收后为 0 字节。

## 本地隔离测试

临时 SQLite 库检查了项目隔离、105 条记录跨三页无重复、429 响应及跨域可见的 Retry-After。启动清理删除了 70 条过期样本。7 万条样本按项目、用户和无匹配消息子串分别查询 40 次，本机接口 p95 分别为 1.41、2.13 和 21.47 毫秒。样本未写入内网实例。结果仅代表单机本地测试，不代表公网或并发负载。

## 上线范围

已验证内网 HTTPS。服务容器未向宿主机发布应用端口。当前不信任转发头，代理后的请求共享来源 IP 限额。外网尚未开放。公网接入前需单独验证入口隔离、真实来源 IP、限流和存储配额。
