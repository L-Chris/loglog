# Loglog 单镜像构建。构建上下文为 loglog/ 目录：
#   docker build -f server/Dockerfile -t loglog:local .
# 需要 web/ 已就位（含 package-lock.json），前端产物由本镜像内的 Rust 服务托管。

FROM node:24-bookworm-slim AS web
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM rust:1.97.1-bookworm AS build
WORKDIR /src
COPY server/ ./
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --no-create-home loglog \
    && mkdir -p /data /app \
    && chown loglog:loglog /data
WORKDIR /app
COPY --from=build /src/target/release/loglog-server /app/loglog-server
COPY --from=web /web/dist /app/web/dist
ENV LOGLOG_CONFIG=/etc/loglog/config.toml \
    LOGLOG_LISTEN=0.0.0.0:8080 \
    LOGLOG_DATA_DIR=/data \
    LOGLOG_STATIC_DIR=/app/web/dist
EXPOSE 8080
VOLUME /data
USER loglog
ENTRYPOINT ["/app/loglog-server"]