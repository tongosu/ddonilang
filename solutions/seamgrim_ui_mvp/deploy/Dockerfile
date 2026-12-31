FROM rust:1-bookworm AS common-cli-builder

WORKDIR /build
COPY tools/common-cli ./tools/common-cli

RUN cargo build --locked --release --manifest-path tools/common-cli/Cargo.toml --target-dir /build/target -p ddonirang-tool --bin ddonilang --no-default-features


FROM python:3.11-slim AS runtime

WORKDIR /app

ENV PYTHONUNBUFFERED=1
ENV DDN_COMMON_CLI_BIN=/usr/local/bin/ddonilang
ENV DDN_EXEC_SERVER_HOST=0.0.0.0
ENV DDN_EXEC_SERVER_PORT=8787
ENV SEAMGRIM_PROJECT_DATA_DIR=/var/lib/seamgrim/project-store
ENV SEAMGRIM_BUILD_DIR=/tmp/seamgrim-build

COPY --from=common-cli-builder /build/target/release/ddonilang /usr/local/bin/ddonilang
COPY solutions/seamgrim_ui_mvp ./solutions/seamgrim_ui_mvp

RUN addgroup --system --gid 10001 seamgrim \
    && adduser --system --uid 10001 --ingroup seamgrim seamgrim \
    && mkdir -p /var/lib/seamgrim/project-store /var/backups/seamgrim/staging /var/log/seamgrim /tmp/seamgrim-build \
    && chown -R seamgrim:seamgrim /app /usr/local/bin/ddonilang /var/lib/seamgrim /var/backups/seamgrim /var/log/seamgrim /tmp/seamgrim-build

USER seamgrim

EXPOSE 8787

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 CMD python -c "import urllib.request; urllib.request.urlopen('http://127.0.0.1:8787/api/health', timeout=3)"

CMD ["python", "solutions/seamgrim_ui_mvp/tools/ddn_exec_server.py", "--host", "0.0.0.0", "--port", "8787"]
