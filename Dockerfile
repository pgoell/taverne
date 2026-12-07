# syntax=docker/dockerfile:1

FROM rust:1.100-slim-trixie@sha256:24516ae4487ab804e3db145c93f7240e58e225587ab9b7c62ea31a218727bf67 AS build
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

FROM gcr.io/distroless/cc-debian13:nonroot@sha256:46bae1955087b0be4992274c775bbc94896c664fad4a45c0ab0cbbb6d4cf47ea
COPY --from=build /taverne /usr/local/bin/taverne
COPY --from=build --chown=nonroot:nonroot /data /data
COPY --from=web /web/dist /web
ENV TAVERNE_DATA=/data \
    TAVERNE_ADDR=0.0.0.0:8000 \
    TAVERNE_WEB=/web
EXPOSE 8000
VOLUME /data
ENTRYPOINT ["/usr/local/bin/taverne"]
