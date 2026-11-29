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

FROM gcr.io/distroless/cc-debian13:nonroot@sha256:29ee70762214fe8190cea04ef1c0a84a8365879e047ce8f911ae5a5ab2355fa2
COPY --from=build /taverne /usr/local/bin/taverne
COPY --from=build --chown=nonroot:nonroot /data /data
ENV TAVERNE_DATA=/data \
    TAVERNE_ADDR=0.0.0.0:8000
EXPOSE 8000
VOLUME /data
ENTRYPOINT ["/usr/local/bin/taverne"]
