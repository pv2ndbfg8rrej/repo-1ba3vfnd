FROM node:20.18.1-bookworm-slim AS web-builder
WORKDIR /app/web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM rust:1.97.0-bookworm AS rust-builder
WORKDIR /app
COPY rust-toolchain.toml Cargo.toml Cargo.lock ./
COPY crates/ ./crates/
RUN cargo build --locked --release -p panel-api -p panel-worker

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 10001 panel \
    && useradd --uid 10001 --gid panel --no-create-home --shell /usr/sbin/nologin panel \
    && mkdir -p /data \
    && chown panel:panel /data
USER panel:panel

FROM runtime AS api
COPY --from=rust-builder /app/target/release/panel-api /usr/local/bin/panel-api
COPY --from=web-builder /app/web/dist /opt/panel/web
ENV PANEL_DATABASE_URL=sqlite:///data/panel.db
ENV PANEL_LISTEN=0.0.0.0:8080
ENV PANEL_WEB_DIST=/opt/panel/web
EXPOSE 8080
VOLUME ["/data"]
ENTRYPOINT ["/usr/local/bin/panel-api"]

FROM runtime AS worker
COPY --from=rust-builder /app/target/release/panel-worker /usr/local/bin/panel-worker
ENTRYPOINT ["/usr/local/bin/panel-worker"]
