# syntax=docker/dockerfile:1

FROM rust:1-bookworm AS builder
WORKDIR /src

COPY Cargo.toml Cargo.lock ./
COPY core ./core

RUN cargo build --release --locked -p relaypoint-daemon --bin relaypointd

FROM debian:bookworm-slim AS runtime
LABEL org.opencontainers.image.source="https://github.com/heliophane/relaypoint" \
      org.opencontainers.image.description="Headless IRCv3 session & persistent history daemon for Relaypoint" \
      org.opencontainers.image.licenses="MIT"

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 1001 relaypoint \
    && useradd --system --uid 1001 --gid relaypoint --home-dir /var/lib/relaypoint --create-home relaypoint \
    && mkdir -p /var/lib/relaypoint /etc/relaypoint \
    && chown -R relaypoint:relaypoint /var/lib/relaypoint /etc/relaypoint

COPY --from=builder /src/target/release/relaypointd /usr/local/bin/relaypointd

USER relaypoint
WORKDIR /var/lib/relaypoint

ENV RELAYPOINT_CONFIG=/var/lib/relaypoint/config.toml \
    RELAYPOINT_DATA_DIR=/var/lib/relaypoint \
    RELAYPOINT_LISTEN=0.0.0.0:7654 \
    RUST_LOG=info

VOLUME ["/var/lib/relaypoint"]
EXPOSE 7654

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD ["/usr/local/bin/relaypointd", "status"]

ENTRYPOINT ["/usr/local/bin/relaypointd"]
CMD ["run"]
