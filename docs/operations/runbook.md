# Backup, restore, and upgrade runbook

This is an operator skeleton for the current single-host Compose spike. The target OpenAPI backup
endpoints are not implemented yet. Automate these steps only after a restore drill has succeeded
on representative data.

Before running Compose commands, load `PANEL_INTERNAL_TOKEN` from the protected host secret file
as described in the production deployment baseline. Unset it when the operator session ends.

## Backup

1. Record the application commit/image digests and `docker compose config`.
2. Stop writes and the worker:

   ```bash
   docker compose stop worker api
   ```

3. Copy the stopped SQLite volume contents and configuration metadata:

   ```bash
   stamp="$(date -u +%Y%m%dT%H%M%SZ)"
   mkdir -p "backups/$stamp/data"
   docker compose cp api:/data/. "backups/$stamp/data"
   docker compose config >"backups/$stamp/compose.rendered.yaml"
   git rev-parse HEAD >"backups/$stamp/git-commit"
   find "backups/$stamp" -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum \
     >"backups/$stamp/SHA256SUMS"
   tar -czf "backups/rust-script-panel-$stamp.tar.gz" -C backups "$stamp"
   ```

4. Start services and verify health:

   ```bash
   docker compose up -d
   curl --fail http://127.0.0.1:8080/api/v1/system/health
   ```

5. Copy the archive to a separate failure domain and apply encryption/access controls there.
   The current spike has no application master key; when encryption is implemented, key material
   must be backed up separately from ordinary data archives.

## Restore drill

1. Verify `SHA256SUMS`, the recorded commit, architecture, and schema compatibility.
2. Restore into a disposable host/project first.
3. Stop services and take a safety backup of the current volume.
4. Replace the volume contents using the API image’s non-root UID:

   ```bash
   restore_dir="/absolute/path/to/extracted-backup"
   docker compose stop worker api
   docker compose run --rm --no-deps \
     --entrypoint sh \
     --volume "$restore_dir/data:/restore:ro" \
     api -c 'rm -rf /data/* /data/.[!.]* /data/..?*; cp -a /restore/. /data/'
   docker compose up -d
   ```

5. Verify health, logs, expected database records, and a fresh backup. Do not delete the safety
   backup until acceptance is complete.

## Upgrade

1. Read release notes and migration notes; confirm amd64/arm64 availability for the host.
2. Run documentation/OpenAPI and Compose validation on the candidate checkout.
3. Create and verify a backup.
4. Build or pull immutable candidate images.
5. Stop the worker, then replace services:

   ```bash
   docker compose stop worker
   docker compose up -d --build api worker
   ```

6. Check health and logs before resuming normal access.

Database migrations are currently forward-only and run at API startup. A binary rollback after a
schema migration is not assumed safe; restore the pre-upgrade backup when compatibility is not
explicitly documented.

## Incident placeholders

- Database corruption: preserve the volume, logs, and checksums before attempting repair.
- Lost internal token: rotate API and worker configuration together during downtime.
- Disk pressure: stop writes; do not manually delete SQLite WAL/SHM files or audit events.
- Failed migration: keep the service stopped and restore the verified pre-upgrade backup.
