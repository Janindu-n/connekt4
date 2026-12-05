FROM rust:slim AS builder
WORKDIR /app

COPY Cargo.toml Cargo.lock* ./
COPY crates crates

RUN cargo build --release -p local-server

FROM debian:bookworm-slim AS runtime
WORKDIR /app

COPY --from=builder /app/target/release/local-server /usr/local/bin/local-server
COPY web ./web

ENV PORT=8787
ENV WEB_DIR=/app/web
EXPOSE 8787

CMD ["local-server"]
