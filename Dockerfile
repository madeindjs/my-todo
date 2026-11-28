# Optional container image. The release binaries from GitHub Actions also run
# as-is on any Linux (static musl builds).
FROM node:24-alpine AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
COPY tests/fixtures /src/tests/fixtures
RUN npm run build

FROM rust:1-alpine AS server
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY src src
COPY migrations migrations
COPY --from=web /src/web/dist web/dist
RUN cargo build --release --locked

FROM scratch
COPY --from=server /src/target/release/my-todo /my-todo
ENV MY_TODO_DB=/data/my-todo.db \
    MY_TODO_LISTEN=0.0.0.0:8080
VOLUME /data
EXPOSE 8080
ENTRYPOINT ["/my-todo"]
CMD ["serve"]
