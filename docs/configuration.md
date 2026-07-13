# Configuration reference

This reference separates settings implemented by the current technical spike from the target
OpenAPI contract. Unknown variables are not assumed to work.

## API process

| Variable | Required | Current default | Purpose |
|---|---:|---|---|
| `PANEL_LISTEN` | no | `0.0.0.0:8080` | Address used inside the process/container. Host publication is controlled separately by Compose. |
| `PANEL_DATABASE_URL` | no | `sqlite://data/panel.db` | SQLx SQLite URL. Compose uses `sqlite:///data/panel.db` on the persistent volume. |
| `PANEL_INTERNAL_TOKEN` | yes | none | Shared token for the spike’s internal worker API. Use a high-entropy value. |
| `PANEL_BOOTSTRAP_WORKER_ID` | no | none | UUID of the portable worker to seed/upsert at API startup. |
| `PANEL_BOOTSTRAP_WORKER_NAME` | no | `portable-worker` | Display name for the bootstrapped worker. |
| `PANEL_WEB_DIST` | no | none | Static web distribution directory. The API image sets `/opt/panel/web`. |
| `RUST_LOG` | no | component-specific info filters | Rust tracing filter. |

## Worker process

| Variable | Required | Current default | Purpose |
|---|---:|---|---|
| `PANEL_API_URL` | no | `http://127.0.0.1:8080` | API base URL. Compose uses `http://api:8080`. |
| `PANEL_WORKER_ID` | yes | none | Worker UUID; must match the bootstrapped worker ID. |
| `PANEL_INTERNAL_TOKEN` | yes | none | Same shared internal token as the API. |
| `PANEL_WORKER_POLL_MS` | no | `2000` | Poll interval in milliseconds. |
| `PANEL_WORKER_ONCE` | no | `false` | Exit after one heartbeat/claim cycle; intended for development. |
| `RUST_LOG` | no | `panel_worker=info` | Rust tracing filter. |

## Compose-only interpolation

| Variable | Default | Purpose |
|---|---|---|
| `PANEL_BIND_ADDRESS` | `127.0.0.1` | Host address used for port publication. Keep loopback unless a reviewed network boundary requires otherwise. |
| `PANEL_PORT` | `8080` | Host port mapped to container port 8080. |

`PANEL_LISTEN` does not change Compose publication because the container must listen on
`0.0.0.0:8080` for the bridge network and health check.

## Secret-file convention

Do not commit a populated `.env`. For a host deployment:

1. Store secret material under `/etc/rust-script-panel/secrets/`.
2. Use owner `root`, a deployment-specific group where needed, directory mode `0750`, and file
   mode `0640` or stricter.
3. Keep the internal token in `/etc/rust-script-panel/secrets/internal-token`.
4. Load it into the deployment command without copying it into the repository:

   ```bash
   PANEL_INTERNAL_TOKEN="$(cat /etc/rust-script-panel/secrets/internal-token)" \
     docker compose up -d --build
   ```

The current spike reads `PANEL_INTERNAL_TOKEN` only. It does **not** implement
`PANEL_INTERNAL_TOKEN_FILE`, Docker secret-file expansion, a setup-token variable, TLS key
loading, or application-level secret encryption configuration. The `X-Setup-Token` in the target
OpenAPI contract is not yet implemented by the current API.
