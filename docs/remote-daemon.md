# Relaypoint Remote Session Daemon (`relaypointd`)

Relaypoint defaults to **Local (Standalone)** mode on your desktop. When you want 24/7 IRC connections, persistent SQLite FTS5 chat history across devices, and seamless catch-up when your laptop wakes up, you can optionally run `relaypointd` on a Debian server (via Docker Compose or native `systemd`) and connect over **Tailscale**.

---

## Option A: Docker Compose on Debian (Recommended Universal Setup)

You don't need to clone the repository or install Rust on your Debian server — `relaypointd` is published to GitHub Container Registry for both `linux/amd64` and `linux/arm64` via [`.github/workflows/relaypointd-ghcr.yml`](../.github/workflows/relaypointd-ghcr.yml) (on pushes to `main`, `v*` tags, and `workflow_dispatch`).

1. On your Debian server, create a directory with a `docker-compose.yml` (or copy [`docker-compose.yml`](../docker-compose.yml) from this repo):
   ```yaml
   services:
     relaypointd:
       image: ghcr.io/heliophane/relaypointd:latest
       container_name: relaypointd
       restart: unless-stopped
       ports:
         - "127.0.0.1:7654:7654"
       volumes:
         - relaypoint_data:/var/lib/relaypoint
       environment:
         RELAYPOINT_DEFAULT_NICK: "relayuser"
         RELAYPOINT_AUTO_AWAY: "true"
         RELAYPOINT_AUTO_AWAY_MESSAGE: "Away (no Relaypoint clients attached)"
         RELAYPOINT_AUTO_AWAY_DELAY_SECS: "60"
         RUST_LOG: "info"

   volumes:
     relaypoint_data:
   ```
   - The container runs as non-root user/group `relaypoint` (`1001:1001`) with a built-in `HEALTHCHECK` (`relaypointd status`). Using the named `relaypoint_data` volume handles UID `1001` ownership automatically on Linux; if you prefer a host bind mount, run `mkdir -p data && sudo chown 1001:1001 data` and mount `./data:/var/lib/relaypoint`.
   - [`docker-compose.yml`](../docker-compose.yml) also includes a commented optional `tailscale` sidecar service if you prefer containerized Tailscale instead of host `tailscale serve`.
   - *(If the GHCR package is private on GitHub, run `echo "$GHCR_TOKEN" | docker login ghcr.io -u <github-user> --password-stdin` first. To build locally from a git clone instead, run `docker compose up -d --build`.)*
2. Start the daemon and check the auto-generated bearer token in the first-run logs:
   ```bash
   docker compose pull
   docker compose up -d
   docker compose logs relaypointd
   ```
   *(If `RELAYPOINT_AUTH_TOKEN` is unset and no config exists on first launch, `relaypointd run` automatically bootstraps `/var/lib/relaypoint/config.toml` and prints a generated `rp_...` token once. Persistent DB, `config.toml`, `master.key`, and encrypted `secrets.enc` live in `relaypoint_data`. To update later, run `docker compose pull && docker compose up -d`.)*
3. Expose the loopback port over your tailnet with automatic HTTPS using Tailscale Serve:
   ```bash
   sudo tailscale serve --bg --https=8443 http://127.0.0.1:7654
   ```
   Your client URL will be:
   ```text
   wss://<your-machine>.<your-tailnet>.ts.net:8443/v1/ws
   ```
   *(Alternatively, bind directly to your server's Tailscale IP in `docker-compose.yml` like `"100.x.y.z:7654:7654"` and connect using `ws://100.x.y.z:7654/v1/ws` — encrypted end-to-end by Tailscale WireGuard.)*

---

## Option B: Native Debian `systemd` Package

1. Build `relaypointd` (and optional `.deb` via `cargo-deb`) on Debian (`amd64` or `arm64`, optionally passing a Cargo target triple such as `aarch64-unknown-linux-gnu`):
   ```bash
   ./scripts/build-debian.sh
   # If using the .deb:
   sudo dpkg -i target/debian/relaypoint-daemon_*.deb
   ```
   Or install manually:
   ```bash
   sudo install -m 0755 target/release/relaypointd /usr/bin/relaypointd
   sudo install -m 0644 deploy/debian/relaypointd.service /lib/systemd/system/relaypointd.service
   ```
   *(See [`deploy/debian/config.toml.example`](../deploy/debian/config.toml.example) and [`deploy/debian/relaypointd.service`](../deploy/debian/relaypointd.service) for the unit configuration.)*
2. Initialize configuration & token:
   ```bash
   # Loopback + `tailscale serve` (recommended):
   sudo relaypointd init --auto-away

   # Or bind directly to the Tailscale IPv4 address (optionally add --self-signed-tls):
   sudo relaypointd init --tailscale --auto-away
   ```
   Save the printed bearer token! Only its salted PBKDF2-HMAC-SHA256 hash (`100,000` iterations) is stored in `/etc/relaypoint/config.toml` (`0600`).
3. Note on `systemd` hardening & permissions: [`relaypointd.service`](../deploy/debian/relaypointd.service) runs with `DynamicUser=yes`, `StateDirectory=relaypoint`, `ConfigurationDirectory=relaypoint`, `ProtectSystem=strict`, and `UMask=0077`. Ensure `/etc/relaypoint/config.toml` is readable by the service if you created it as `root` with `0600` (or let systemd load credentials/config owned by the service directory). On Linux, [`FileSecretStore`](../core/relaypoint-storage/src/secrets.rs) encrypts IRC passwords with `ChaCha20-Poly1305` in `secrets.enc`, resolving its 32-byte master key in order from `RELAYPOINT_MASTER_KEY_FILE`, `$CREDENTIALS_DIRECTORY/master.key` (systemd credentials), or `<secrets_dir>/master.key`.
4. Enable & start the service:
   ```bash
   sudo systemctl daemon-reload
   sudo systemctl enable --now relaypointd
   sudo tailscale serve --bg --https=8443 http://127.0.0.1:7654
   ```

---

## Migrating Your Existing Desktop History (`relaypoint.db`)

If you have already been using Relaypoint locally on macOS (or Windows) and want to move your servers, preferences, channel read markers, and FTS5 message history onto your Debian server:

1. Locate your local database:
   - **macOS:** `~/Library/Application Support/Relaypoint/relaypoint.db` (also shown inside **Settings (`⌘,`) → Migrating Local History to Debian Server**).
   - **Windows:** `%LOCALAPPDATA%\Relaypoint\relaypoint.db`.
2. Quit your local Relaypoint app (so SQLite WAL checkpoints cleanly) and copy `relaypoint.db` to the Debian server:
   ```bash
   scp ~/Library/Application\ Support/Relaypoint/relaypoint.db my-debian-box:/tmp/local-relaypoint.db
   ```
3. Import into the daemon database (merges by default; pass `--replace` to overwrite existing daemon DB contents):
   - **Docker Compose:**
     ```bash
     docker compose stop relaypointd
     docker compose run --rm -v /tmp/local-relaypoint.db:/tmp/import.db:ro relaypointd \
       import-db --source /tmp/import.db
     docker compose start relaypointd
     ```
   - **Native systemd:**
     ```bash
     sudo systemctl stop relaypointd
     sudo relaypointd import-db --source /tmp/local-relaypoint.db --dest-db /var/lib/relaypoint/relaypoint.db
     sudo systemctl start relaypointd
     ```
4. Remove `/tmp/local-relaypoint.db`. Because macOS Keychain / Windows Credential Manager secrets are not stored inside `relaypoint.db`, `import-db` prints any servers that need their SASL/NickServ/PASS password re-entered once in **Edit / Auth…** (`ServerConfigSheet`, which stores them in the daemon's encrypted `ChaCha20-Poly1305` `secrets.enc` vault on Debian).

---

## Connecting the Desktop Client

1. Open **Relaypoint → Settings (`⌘,`)**.
2. Under **Session Mode**, switch from **Local (This Mac)** to **Remote Server (Tailscale / Debian)**.
3. Enter your daemon WebSocket URL (`wss://<host>.ts.net:8443/v1/ws` or `ws://100.x.y.z:7654/v1/ws`) and paste your Bearer Token (stored securely in macOS Keychain under `com.relaypoint.irc.remote`).
4. Click **Test Connection** to verify handshake, daemon version, RTT, server count, and TLS certificate fingerprint (if using a self-signed certificate, click **Pin Fingerprint** when the observed SHA-256 fingerprint appears), then click **Apply & Switch to Remote**.

Notes in Remote mode:
- You can switch back to **Local (This Mac)** anytime without losing your local database.
- Raw IRC wire logs stream on demand only while **Protocol DevTools (`⌥⌘I`)** is open to conserve bandwidth.
- Client TLS cert/key PEM paths for `SASL EXTERNAL` refer to file paths on the remote daemon host, not your laptop.
- Plain `ws://` is accepted automatically for loopback (`127.0.0.1`, `::1`, `localhost`) and Tailscale (`100.64.0.0/10`, `fd7a:115c:a1e0::/48`, `*.ts.net`); other hosts require `wss://` unless **Allow plain ws:// outside Tailscale / localhost** is checked.

---

## CLI, Endpoints & Environment Variables

### Commands (`relaypointd`)
- `relaypointd init [--config <path>] [--data-dir <dir>] [--listen <addr>] [--default-nick <nick>] [--tailscale] [--self-signed-tls] [--auto-away] [--force]` — create config (`0600`), provision bearer token, optionally detect `tailscale ip -4`, and optionally generate a self-signed cert + SHA-256 fingerprint.
- `relaypointd run [--config <path>]` — run the headless IRCv3 + WebSocket daemon (auto-bootstraps config and token on first run if missing and `RELAYPOINT_AUTH_TOKEN` is unset).
- `relaypointd token rotate [--config <path>]` — generate a new bearer token and update `auth_token_hash` (restart `relaypointd` to apply).
- `relaypointd import-db --source <path> [--config <path>] [--dest-db <path>] [--replace]` — migrate a local `relaypoint.db` into the daemon DB.
- `relaypointd status [--config <path>]` — query the daemon's HTTP `GET /v1/health` endpoint (`GET /v1/ws` serves authenticated WebSocket upgrades).

### Environment Variables
- `RELAYPOINT_CONFIG`: Config file path (defaults to `/etc/relaypoint/config.toml`; set to `/var/lib/relaypoint/config.toml` in [`Dockerfile`](../Dockerfile)).
- `RELAYPOINT_LISTEN`, `RELAYPOINT_DATA_DIR`, `RELAYPOINT_DB_PATH`: Listen address, data dir, and SQLite DB path overrides.
- `RELAYPOINT_AUTH_TOKEN` (hashed automatically via PBKDF2-HMAC-SHA256) or `RELAYPOINT_AUTH_TOKEN_HASH`: Bearer auth overrides.
- `RELAYPOINT_DEFAULT_NICK`, `RELAYPOINT_SKIP_DEFAULT_SEED`: Default nick and initial server-seeding control.
- `RELAYPOINT_AUTO_AWAY`, `RELAYPOINT_AUTO_AWAY_MESSAGE`, `RELAYPOINT_AUTO_AWAY_DELAY_SECS`: Auto-`AWAY` configuration when all desktop clients detach.
- `RELAYPOINT_TLS_CERT`, `RELAYPOINT_TLS_KEY`: PEM certificate/key overrides for `wss://`.
- `RELAYPOINT_SECRETS_DIR`, `RELAYPOINT_MASTER_KEY_FILE`, systemd `CREDENTIALS_DIRECTORY` (`master.key`): Linux `FileSecretStore` (`secrets.enc`) directory and 32-byte master key overrides.
- `RUST_LOG`: `tracing` log filter (default `info`).
