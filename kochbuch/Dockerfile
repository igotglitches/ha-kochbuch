# Stage 1: build the Svelte frontend into static files
FROM node:26-alpine AS frontend
WORKDIR /src/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
RUN npm test && npm run build

# Stage 2: Python runtime
FROM python:3.14-slim
ARG BUILD_VERSION=dev
ARG BUILD_ARCH=amd64
ENV PYTHONDONTWRITEBYTECODE=1 \
    PYTHONUNBUFFERED=1 \
    KOCHBUCH_VERSION=${BUILD_VERSION} \
    KOCHBUCH_DATA=/data \
    KOCHBUCH_STATIC=/app/static

WORKDIR /app
COPY backend/requirements.txt ./
RUN pip install --no-cache-dir -r requirements.txt
COPY backend/app ./app
COPY --from=frontend /src/backend/static ./static

LABEL io.hass.type="addon" \
      io.hass.arch="${BUILD_ARCH}" \
      io.hass.version="${BUILD_VERSION}" \
      org.opencontainers.image.source="https://github.com/igotglitches/ha-kochbuch"

EXPOSE 8099
CMD ["python", "-m", "app.run"]
