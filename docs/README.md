# Documentation baseline

The files under `design/` define the target MVP contract and design. They are not a statement
that the technical spike already implements every endpoint or page. The currently implemented
surface remains the one documented in the repository root `README.md`.

- [OpenAPI contract](design/openapi.yaml)
- [Database design](design/database-design.md)
- [Reference schema](design/schema.sql)
- [Page design](design/page-design.md)
- [Cross-artifact consistency record](design/consistency-check.md)
- [Offline prototype](prototype/index.html)
- [Configuration reference](configuration.md)
- [Production deployment baseline](deployment/production.md)
- [Reverse-proxy baseline](deployment/reverse-proxy.md)
- [Backup, restore, and upgrade runbook](operations/runbook.md)
- [amd64 and arm64 build guidance](builds.md)

## Validate

Node.js 20.19+ in the Node 20 line (or Node 22.12+) and npm 10 are required. Tool versions are
exact in `package.json` and the complete dependency graph is locked in `package-lock.json`.

- `@redocly/cli` `2.37.0`, published 2026-07-03.
- `yaml` `2.9.0`, published 2026-05-11.

Both direct dependencies were more than seven days old when this baseline was created.

```bash
npm ci --prefix docs --ignore-scripts
npm run check --prefix docs
```

The custom validation checks local references, operation IDs, permission names, security scheme
references, CSRF coverage, path parameters, optimistic-write responses, setup endpoints, the
frozen Run fields, and MVP audit retention.
