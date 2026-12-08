# syntax=docker/dockerfile:1.7@sha256:a57df69d0ea827fb7266491f2813635de6f17269be881f696fbfdf2d83dda33e

# PostgreSQL 服务端镜像：备份客户端（pg_dump/pg_restore）从这里取，与 compose 同源、
# 版本严格一致。升级数据库版本时只需同步修改这里与 deploy/compose.yaml。
ARG POSTGRES_IMAGE=postgres:18-bookworm@sha256:bbf83594798e144bff365a9c191c5d779f181fb3135902064ab8ff11918020fc

FROM node:26.14.0-bookworm-slim@sha256:c54438ba7af5c051f986abcbd084d07111a0c442343f3c27941806a4dddcb57c AS frontend-builder

WORKDIR /app/frontend
COPY frontend/package.json frontend/pnpm-lock.yaml ./
RUN npm install --global "$(node -p 'require("./package.json").packageManager')" \
    && pnpm install --frozen-lockfile
COPY frontend ./
COPY release/version.yaml /app/release/version.yaml
ARG MUXRELAY_VERSION=
ENV MUXRELAY_VERSION=${MUXRELAY_VERSION}
RUN pnpm build

FROM rust:1.100.0-bookworm@sha256:75d26c23c24cc6ea1cdabf0714a6bff8fd7bf3248716043fd7ae86dac7f41b94 AS backend-builder

WORKDIR /app/backend
ARG TARGETARCH
ARG MUXRELAY_VERSION=
ARG MUXRELAY_GIT_SHA=unknown
ARG MUXRELAY_BUILD_TIME=unknown
ARG MUXRELAY_BUILD_TYPE=release
ENV CARGO_TARGET_DIR=/app/backend/target/${TARGETARCH}
ENV MUXRELAY_VERSION=${MUXRELAY_VERSION}
ENV MUXRELAY_GIT_SHA=${MUXRELAY_GIT_SHA}
ENV MUXRELAY_BUILD_TIME=${MUXRELAY_BUILD_TIME}
ENV MUXRELAY_BUILD_TYPE=${MUXRELAY_BUILD_TYPE}
ENV VEIL_SKIP_UI_BUILD=1
COPY scripts/prepare-veil.sh /app/scripts/prepare-veil.sh
COPY scripts/patches/veil-library.patch /app/scripts/patches/veil-library.patch
RUN sh /app/scripts/prepare-veil.sh
COPY backend/Cargo.toml backend/Cargo.lock ./
COPY backend/apps ./apps
COPY backend/crates ./crates
COPY backend/migrations ./migrations
COPY release/version.yaml /app/release/version.yaml
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/backend/target \
    cargo build --release --locked --bin muxrelay \
    && cp "${CARGO_TARGET_DIR}/release/muxrelay" /tmp/muxrelay

# 备份客户端来源：与 compose 服务端同一固定镜像，版本一致。
FROM ${POSTGRES_IMAGE} AS pg-client

FROM debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e AS runtime-base

ENV TZ=UTC

# 运行时基础只从 Debian 官方源补 libpq（pg_dump 的动态依赖；ABI 兼容，无需引入第三方
# APT 源）。pg_dump/pg_restore 二进制由 pg-client stage COPY，构建期不依赖运行时安装。
# 更新基础镜像已有的系统包，使固定 digest 的镜像也能获取 Debian 安全更新。
RUN apt-get update \
    && DEBIAN_FRONTEND=noninteractive apt-get upgrade -y \
    && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends ca-certificates curl tzdata libpq5 \
    && install -d /usr/lib/postgresql/18/bin \
    && ln -snf "/usr/share/zoneinfo/${TZ}" /etc/localtime \
    && printf '%s\n' "${TZ}" > /etc/timezone \
    && groupadd --system --gid 10001 muxrelay \
    && useradd --system --uid 10001 --gid muxrelay --home-dir /app --shell /usr/sbin/nologin muxrelay \
    && install -d -o muxrelay -g muxrelay \
        /app/bin /app/deploy /app/.runtime/data /app/.runtime/logs /app/web \
    && rm -rf /var/lib/apt/lists/*

COPY --from=pg-client /usr/lib/postgresql/18/bin/pg_dump /usr/lib/postgresql/18/bin/pg_dump
COPY --from=pg-client /usr/lib/postgresql/18/bin/pg_restore /usr/lib/postgresql/18/bin/pg_restore
RUN /usr/lib/postgresql/18/bin/pg_dump --version \
    && /usr/lib/postgresql/18/bin/pg_restore --version

# 分发镜像须随附本项目及第三方组件的许可证与 NOTICE
COPY LICENSE NOTICE /app/
COPY licenses /app/licenses

WORKDIR /app
ENV MUXRELAY_DEPLOYMENT_MODE=docker
ENV PATH="/app/bin:/usr/lib/postgresql/18/bin:${PATH}"

EXPOSE 8080

# 全新数据库初始化与依赖就绪需要启动宽限期
HEALTHCHECK --interval=30s --timeout=5s --start-period=5m --retries=3 \
    CMD curl -fsS http://127.0.0.1:8080/healthz || exit 1

CMD ["/app/bin/muxrelay"]

FROM runtime-base AS runtime

COPY --from=backend-builder --chown=muxrelay:muxrelay /tmp/muxrelay /app/bin/muxrelay
COPY --from=frontend-builder --chown=muxrelay:muxrelay /app/frontend/dist ./web/dist
USER muxrelay

FROM runtime-base AS runtime-prebuilt

ARG TARGETARCH
ARG MUXRELAY_PREBUILT_DIR=dist/docker

COPY --chown=muxrelay:muxrelay ${MUXRELAY_PREBUILT_DIR}/linux-${TARGETARCH}/muxrelay /app/bin/muxrelay
COPY --chown=muxrelay:muxrelay ${MUXRELAY_PREBUILT_DIR}/web/dist ./web/dist
RUN chmod +x /app/bin/muxrelay
USER muxrelay
