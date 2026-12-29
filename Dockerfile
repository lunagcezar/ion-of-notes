# syntax=docker/dockerfile:1

# Server-only image: no eframe/egui/wgpu, no window, no X server.
FROM rust:1.100.1-bookworm@sha256:348bbd81d9ca743b08e1093f830fb4c0460cedbf34e99689bb8f68872a33efd8 AS builder

WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY crates ./crates
COPY locales ./locales
COPY tests ./tests

ARG ION_SERVER_FEATURES=""
RUN cargo build --release --locked --no-default-features --bin ion-of-notes-server --features "$ION_SERVER_FEATURES"

# Dedicated external backup image: CLI plus Restic/OpenSSH, no server listener.
FROM debian:bookworm-slim@sha256:734a72b3d6142a71993b4bc580ca01d8ca687f77a2c422d96a961d3376b179bc AS backup
LABEL org.opencontainers.image.licenses=AGPL-3.0-only

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates openssh-client restic \
    && rm -rf /var/lib/apt/lists/*
RUN useradd --create-home --uid 10001 ion

COPY --from=builder /src/target/release/ion-of-notes-server /usr/local/bin/ion-of-notes-server
COPY scripts/bash/backup-restic.sh /usr/local/bin/backup-restic
COPY scripts/bash/backup-restic-maintenance.sh /usr/local/bin/backup-restic-maintenance
COPY LICENSE /usr/share/licenses/ion-of-notes/LICENSE
RUN chmod 0755 /usr/local/bin/backup-restic /usr/local/bin/backup-restic-maintenance

RUN mkdir -p /data /tmp && chown ion:ion /data /tmp
ENV ION_OF_NOTES_DATA_DIR=/data \
    ION_OF_NOTES_BACKUP_STAGING=/tmp/ion-notes-backup \
    XDG_CACHE_HOME=/tmp/restic-cache
RUN mkdir -p /data-lock && chown ion:ion /data-lock
USER ion
VOLUME ["/data"]

ENTRYPOINT ["backup-restic"]
CMD ["--once"]

FROM debian:bookworm-slim@sha256:734a72b3d6142a71993b4bc580ca01d8ca687f77a2c422d96a961d3376b179bc AS runtime
LABEL org.opencontainers.image.licenses="AGPL-3.0-only"

# rusqlite is bundled, so SQLite needs no runtime package. curl is only for
# the healthcheck; ca-certificates is for outgoing TLS webhooks.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl passwd \
    && rm -rf /var/lib/apt/lists/*

RUN useradd --create-home --uid 10001 ion

COPY --from=builder /src/target/release/ion-of-notes-server /usr/local/bin/ion-of-notes-server
COPY LICENSE /usr/share/licenses/ion-of-notes/LICENSE

RUN mkdir -p /data && chown ion:ion /data
# Keep SQLite, uploads, remembered-session metadata and staging on the volume.
ENV ION_OF_NOTES_DATA_DIR=/data
RUN mkdir -p /data-lock && chown ion:ion /data-lock
USER ion

EXPOSE 8787
VOLUME ["/data"]

HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8787/health || exit 1

ENTRYPOINT ["ion-of-notes-server"]
CMD ["--serve", "0.0.0.0:8787", "--database", "/data/ion-of-notes.sqlite3"]
