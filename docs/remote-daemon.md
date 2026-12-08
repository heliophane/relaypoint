# Relaypoint Remote Session Daemon (`relaypointd`)

Relaypoint defaults to **Local (Standalone)** mode on your desktop. When you want 24/7 IRC connections, persistent SQLite FTS5 chat history across devices, and seamless catch-up when your laptop wakes up, you can optionally run `relaypointd` on a Debian server (via Docker Compose or native `systemd`) and connect over **Tailscale**.

---

## Option A: Docker Compose on Debian (Recommended Universal Setup)

You don't need to clone the repository or install Rust on your Debian server — `relaypointd` is published to GitHub Container Registry for both `linux/amd64` and `linux/arm64` via [`.github/workflows/relaypointd-ghcr.yml`](../.github/workflows/relaypointd-ghcr.yml).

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
   *(If the GHCR package is private, run `echo "$GHCR_TOKEN" | docker login ghcr.io -u <github-user> --password-stdin` first. To build locally from a git clone instead, run `docker compose up -d --build`.)*
2. Start the daemon and check the auto-generated bearer token in the first-run logs:
   ```bash
   docker compose pull
   docker compose up -d
   docker compose logs relaypointd
   ```
   *(Or set `RELAYPOINT_AUTH_TOKEN` in `docker-compose.yml` before starting. Persistent DB, `config.toml`, and encrypted secrets live in the `relaypoint_data` Docker volume. To update later, run `docker compose pull && docker compose up -d`.)*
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

1. Build `relaypointd` (and optional `.deb`) on Debian (`amd64` or `arm64`):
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
2. Initialize configuration & token:
   ```bash
   # Loopback + `tailscale serve` (recommended):
   sudo relaypointd init --auto-away

   # Or bind directly to the Tailscale IPv4 address (optionally add --self-signed-tls):
   sudo relaypointd init --tailscale --auto-away
   ```
   Save the printed bearer token! Only its PBKDF2-HMAC-SHA256 hash is stored in `/etc/relaypoint/config.toml`.
3. Enable & start the service:
   ```bash
   sudo systemctl daemon-reload
   sudo systemctl enable --now relaypointd
   sudo tailscale serve --bg --https=8443 http://127.0.0.1:7654
   ```

---

## Migrating Your Existing Desktop History (`relaypoint.db`)

If you have already been using Relaypoint locally on macOS (or Windows) and want to move your servers, preferences, channel read markers, and FTS5 message history onto your Debian server:

1. Locate your local database:
   - **macOS:** `~/Library/Application Support/Relaypoint/relaypoint.db` (shown inside **Settings → Session Mode**).
   - **Windows:** `%LOCALAPPDATA%\Relaypoint\relaypoint.db`.
2. Quit your local Relaypoint app (so SQLite WAL checkpoints cleanly) and copy `relaypoint.db` to the Debian server:
   ```bash
   scp ~/Library/Application\ Support/Relaypoint/relaypoint.db my-debian-box:/tmp/local-relaypoint.db
   ```
3. Import into the daemon database:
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
4. Remove `/tmp/local-relaypoint.db`. Because macOS Keychain / Windows Credential Manager secrets are not stored inside `relaypoint.db`, `import-db` will list any servers that need their SASL/NickServ password re-entered once in **Edit Server & Authentication** (the daemon then stores them in its encrypted `ChaCha20-Poly1305` file vault on Debian).

---

## Connecting the Desktop Client

1. Open **Relaypoint → Settings (`⌘,`)**.
2. Under **Session Mode**, switch from **Local (This Mac)** to **Remote Server**.
3. Enter your daemon WebSocket URL (`wss://<host>.ts.net:8443/v1/ws` or `ws://100.x.y.z:7654/v1/ws`) and paste your Bearer Token (stored securely in macOS Keychain).
4. Click **Test Connection** to verify handshake, RTT, and TLS certificate fingerprint, then click **Apply & Switch**.

You can switch back to **Local (This Mac)** anytime without losing your local database.

---

## CLI & Token Management

- Check health: `relaypointd status`
- Rotate bearer token: `relaypointd token rotate` (then restart `relaypointd`)
- Environment variable overrides (useful in Docker):
  - `RELAYPOINT_LISTEN`, `RELAYPOINT_DATA_DIR`, `RELAYPOINT_DB_PATH`
  - `RELAYPOINT_AUTH_TOKEN` (hashed automatically) or `RELAYPOINT_AUTH_TOKEN_HASH`
  - `RELAYPOINT_DEFAULT_NICK`, `RELAYPOINT_SKIP_DEFAULT_SEED`
  - `RELAYPOINT_AUTO_AWAY`, `RELAYPOINT_AUTO_AWAY_MESSAGE`, `RELAYPOINT_AUTO_AWAY_DELAY_SECS`
  - `RELAYPOINT_TLS_CERT`, `RELAYPOINT_TLS_KEY`, `RELAYPOINT_MASTER_KEY_FILE`
