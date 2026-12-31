# Loglog 部署

内网部署示例文件。完整步骤、代理与外网阶段注意事项见 [../README.md「容器与部署」](../README.md#容器与部署)。

- `docker-compose.yml`：接入由 `LOGLOG_PROXY_NETWORK` 指定的外部网络，只在容器网络暴露 8080，数据卷 `loglog-data`。
- `.env.example`：复制为 `.env`，设置代理网络名并填入随机管理员凭据（经环境变量注入，不落配置文件）。
- `config.toml`：从 `../server/config.example.toml` 复制，替换写入凭据与允许来源；容器内 `listen = "0.0.0.0:8080"`、`data_dir = "/data"`。

真实 `.env` 与 `config.toml` 已被 `.gitignore` 排除，不要提交。
