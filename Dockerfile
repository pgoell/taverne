# syntax=docker/dockerfile:1

FROM rust:1.100-slim-trixie@sha256:391b75c3f92c9be38199a8c5b93a4e05394f1b33e288aac99f327706f918a578 AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src src
COPY benches benches
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked --bin taverne \
    && cp target/release/taverne /taverne \
    && mkdir /data

FROM oven/bun:1.4.5-slim@sha256:b780593f3e10918cbdaec3d5a08d52224b9198069a65eb47812085c2ec007643 AS web
WORKDIR /web
COPY frontend/package.json frontend/bun.lock ./
RUN bun install --frozen-lockfile
COPY frontend/index.html frontend/vite.config.ts frontend/tsconfig.json ./
COPY frontend/src src
RUN bun --bun run vite build

FROM gcr.io/distroless/cc-debian13:nonroot@sha256:29ee70762214fe8190cea04ef1c0a84a8365879e047ce8f911ae5a5ab2355fa2
COPY --from=build /taverne /usr/local/bin/taverne
COPY --from=build --chown=nonroot:nonroot /data /data
COPY --from=web /web/dist /web
ENV TAVERNE_DATA=/data \
    TAVERNE_ADDR=0.0.0.0:8000 \
    TAVERNE_WEB=/web
EXPOSE 8000
VOLUME /data
ENTRYPOINT ["/usr/local/bin/taverne"]
