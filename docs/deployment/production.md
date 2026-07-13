# Production deployment baseline

## Status and boundary

The current repository is a technical spike, not a production-ready application. In particular,
it does not yet implement user login, RBAC enforcement, CSRF handling, the setup endpoints,
application secret encryption, real script execution, or enforceable per-run network isolation.
Do not expose it to an untrusted network or describe those target-contract features as available.

This baseline defines the intended host layout, loopback publication, persistence, validation,
and operational steps so later implementation can inherit a safe deployment shape.

## Host prerequisites

- Linux host with Docker Engine 27 and Docker Compose 2.
- A dedicated deployment account with controlled Docker access.
- Persistent space for the `panel-data` volume and a separate backup destination.
- Node.js 20/npm 10 only when validating documentation on the host.
- A same-host reverse proxy or private overlay/VPN if remote access is required.

## Prepare configuration

```bash
sudo install -d -m 0750 /etc/rust-script-panel/secrets
openssl rand -hex 32 | sudo tee /etc/rust-script-panel/secrets/internal-token >/dev/null
sudo chmod 0640 /etc/rust-script-panel/secrets/internal-token
cp .env.example .env
```

Keep `PANEL_BIND_ADDRESS=127.0.0.1`. The `.env.example` token is development-only; do not copy it
into a real deployment. Prefer loading the token from the host secret file at invocation time:

```bash
export PANEL_INTERNAL_TOKEN="$(sudo cat /etc/rust-script-panel/secrets/internal-token)"
docker compose up -d --build
```

Load the token in every operator shell that invokes Compose, and `unset PANEL_INTERNAL_TOKEN`
when finished.

The Compose project publishes only `127.0.0.1:8080` by default. The worker remains on the
internal control network and the Docker socket is not mounted.

## Verify the current spike

```bash
docker compose ps
curl --fail http://127.0.0.1:8080/api/v1/system/health
curl --fail http://127.0.0.1:8080/api/v1/system/capabilities
docker compose logs --tail=100 api worker
```

The capability response intentionally reports run network modes as unsupported. A healthy
response does not imply that target OpenAPI endpoints or real execution are implemented.

## Production controls required before public exposure

- Implement and test login, Session, RBAC, CSRF, and first-admin setup.
- Replace the shared internal token design if the threat model requires per-worker identity.
- Implement encryption/key rotation for stored credentials and secrets.
- Enforce script sandboxing, resource limits, and declared network policies.
- Put TLS and request limits at a reviewed reverse proxy.
- Establish external monitoring, alerting, log retention, backup verification, and restore drills.
- Pin released images by immutable digest instead of building an unreviewed checkout in place.

See [reverse-proxy.md](reverse-proxy.md) for a loopback proxy baseline and
[the runbook](../operations/runbook.md) for backup, restore, and upgrades.
