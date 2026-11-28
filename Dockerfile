# The public demo's image (reminders.johnmark.tech). Built by GitHub
# Actions (.github/workflows/image.yml), never on the server.
FROM node:22-bookworm-slim AS web
ENV CI=true
RUN corepack enable
WORKDIR /app/web
COPY web/package.json web/pnpm-lock.yaml web/pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile
COPY web/ ./
RUN pnpm build

FROM rust:1.99.1-bookworm AS app
WORKDIR /app
COPY . .
ENV SQLX_OFFLINE=true
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update -qq && apt-get install -y -qq --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=app /app/target/release/care-reminders /usr/local/bin/care-reminders
COPY --from=web /app/web/dist web/dist
COPY evalset/recorded evalset/recorded
COPY deploy/start.sh deploy/start.sh
RUN useradd --system --uid 10001 app && chown -R app /app
USER app
ENV BIND_ADDR=0.0.0.0:3000 WEB_DIR=/app/web/dist DEMO_FHIR_URL=http://127.0.0.1:8080/fhir
EXPOSE 3000
ENTRYPOINT ["deploy/start.sh"]
