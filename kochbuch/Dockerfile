# Stage 1: build the Svelte frontend into static files
FROM node:26-alpine AS frontend
WORKDIR /src/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
RUN npm test && npm run build

# Stage 2: build the Rust backend
FROM rust:1-slim-trixie AS backend
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config libssl-dev \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /src/backend
COPY backend/Cargo.toml backend/Cargo.lock ./
COPY backend/src ./src
RUN cargo build --release --locked

# Stage 3: runtime
FROM debian:trixie-slim
ARG BUILD_VERSION=dev
ARG BUILD_ARCH=amd64
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libssl3t64 \
    && rm -rf /var/lib/apt/lists/*
ENV KOCHBUCH_VERSION=${BUILD_VERSION} \
    KOCHBUCH_DATA=/data \
    KOCHBUCH_STATIC=/app/static

WORKDIR /app
COPY --from=backend /src/backend/target/release/kochbuch ./kochbuch
COPY --from=frontend /src/backend/static ./static

LABEL io.hass.type="addon" \
      io.hass.arch="${BUILD_ARCH}" \
      io.hass.version="${BUILD_VERSION}" \
      org.opencontainers.image.source="https://github.com/igotglitches/ha-kochbuch"

EXPOSE 8099
CMD ["/app/kochbuch"]
