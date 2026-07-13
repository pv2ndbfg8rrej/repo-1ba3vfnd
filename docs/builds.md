# amd64 and arm64 image builds

The Dockerfile uses Debian Bookworm Rust, Node, and runtime bases that publish amd64 and arm64
variants. Multi-platform commands define the build path; each release still requires validation
on real hardware for every supported architecture.

## Native single-platform build

```bash
docker build --target api --tag rust-script-panel-api:local .
docker build --target worker --tag rust-script-panel-worker:local .
```

Record the host architecture with `docker info --format '{{.Architecture}}'`.

## Multi-platform build

Use a BuildKit container builder whose `docker buildx inspect --bootstrap` output lists both
`linux/amd64` and `linux/arm64`. Install QEMU/binfmt through the host’s reviewed provisioning
process when cross-building; do not use an unpinned privileged helper in release automation.

```bash
docker buildx create --name panel-multiarch --driver docker-container --use
docker buildx inspect --bootstrap

docker buildx build \
  --platform linux/amd64,linux/arm64 \
  --target api \
  --tag registry.example.com/rust-script-panel-api:VERSION \
  --push .

docker buildx build \
  --platform linux/amd64,linux/arm64 \
  --target worker \
  --tag registry.example.com/rust-script-panel-worker:VERSION \
  --push .
```

Use immutable digests from the resulting manifest in production. `--load` supports only one
platform at a time; use it for local smoke tests:

```bash
docker buildx build --platform linux/amd64 --target api --load \
  --tag rust-script-panel-api:amd64 .
```

For each architecture, verify image startup, `/api/v1/system/health`, SQLite migration, worker
heartbeat, and backup/restore before declaring that architecture supported.
