PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA busy_timeout = 5000;

CREATE TABLE users (
    id TEXT PRIMARY KEY,
    username TEXT NOT NULL,
    username_normalized TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL,
    email TEXT,
    email_normalized TEXT,
    password_hash TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'disabled', 'locked')),
    failed_login_count INTEGER NOT NULL DEFAULT 0 CHECK (failed_login_count >= 0),
    locked_until_ms INTEGER,
    password_changed_at_ms INTEGER NOT NULL,
    last_login_at_ms INTEGER,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    deleted_at_ms INTEGER,
    row_version INTEGER NOT NULL DEFAULT 1 CHECK (row_version > 0)
) STRICT;

CREATE UNIQUE INDEX users_email_normalized_uq
    ON users(email_normalized)
    WHERE email_normalized IS NOT NULL AND deleted_at_ms IS NULL;

CREATE INDEX users_status_idx
    ON users(status, deleted_at_ms);

CREATE TABLE sessions (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash BLOB NOT NULL UNIQUE,
    csrf_secret_hash BLOB NOT NULL,
    source_ip TEXT,
    user_agent TEXT,
    created_at_ms INTEGER NOT NULL,
    last_seen_at_ms INTEGER NOT NULL,
    idle_expires_at_ms INTEGER NOT NULL,
    absolute_expires_at_ms INTEGER NOT NULL,
    revoked_at_ms INTEGER,
    revoke_reason TEXT,
    CHECK (idle_expires_at_ms <= absolute_expires_at_ms)
) STRICT;

CREATE INDEX sessions_user_active_idx
    ON sessions(user_id, revoked_at_ms, absolute_expires_at_ms);

CREATE TABLE roles (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    name_normalized TEXT NOT NULL UNIQUE,
    description TEXT NOT NULL DEFAULT '',
    is_system INTEGER NOT NULL DEFAULT 0 CHECK (is_system IN (0, 1)),
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    row_version INTEGER NOT NULL DEFAULT 1 CHECK (row_version > 0)
) STRICT;

CREATE TABLE permissions (
    id TEXT PRIMARY KEY,
    permission_key TEXT NOT NULL UNIQUE,
    description TEXT NOT NULL
) STRICT;

CREATE TABLE role_permissions (
    role_id TEXT NOT NULL REFERENCES roles(id) ON DELETE CASCADE,
    permission_id TEXT NOT NULL REFERENCES permissions(id) ON DELETE CASCADE,
    granted_at_ms INTEGER NOT NULL,
    granted_by_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    PRIMARY KEY (role_id, permission_id)
) STRICT;

CREATE TABLE user_roles (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    role_id TEXT NOT NULL REFERENCES roles(id) ON DELETE RESTRICT,
    granted_at_ms INTEGER NOT NULL,
    granted_by_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    PRIMARY KEY (user_id, role_id)
) STRICT;

CREATE INDEX user_roles_role_idx
    ON user_roles(role_id, user_id);

CREATE TABLE runtime_profiles (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    name_normalized TEXT NOT NULL UNIQUE,
    language TEXT NOT NULL
        CHECK (language IN ('shell', 'python', 'javascript', 'typescript')),
    image_reference TEXT NOT NULL,
    image_digest TEXT NOT NULL,
    entrypoint_json TEXT NOT NULL CHECK (json_valid(entrypoint_json)),
    default_args_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(default_args_json)),
    package_manager TEXT,
    cpu_millis INTEGER CHECK (cpu_millis IS NULL OR cpu_millis > 0),
    memory_bytes INTEGER CHECK (memory_bytes IS NULL OR memory_bytes > 0),
    pids_limit INTEGER CHECK (pids_limit IS NULL OR pids_limit > 0),
    ephemeral_disk_bytes INTEGER CHECK (ephemeral_disk_bytes IS NULL OR ephemeral_disk_bytes > 0),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    is_system INTEGER NOT NULL DEFAULT 0 CHECK (is_system IN (0, 1)),
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    row_version INTEGER NOT NULL DEFAULT 1 CHECK (row_version > 0)
) STRICT;

CREATE INDEX runtime_profiles_language_active_idx
    ON runtime_profiles(language, is_active);

CREATE TABLE repository_credentials (
    id TEXT PRIMARY KEY,
    auth_kind TEXT NOT NULL
        CHECK (auth_kind IN ('https_token', 'ssh_deploy_key')),
    username TEXT,
    encrypted_secret BLOB NOT NULL,
    nonce BLOB NOT NULL,
    key_version INTEGER NOT NULL CHECK (key_version > 0),
    ssh_host_fingerprint TEXT,
    created_by_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at_ms INTEGER NOT NULL,
    rotated_at_ms INTEGER,
    CHECK (
        (auth_kind = 'https_token' AND ssh_host_fingerprint IS NULL)
        OR
        (auth_kind = 'ssh_deploy_key' AND ssh_host_fingerprint IS NOT NULL)
    )
) STRICT;

CREATE TABLE repositories (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    name_normalized TEXT NOT NULL UNIQUE,
    remote_url TEXT NOT NULL,
    branch_name TEXT NOT NULL DEFAULT 'main',
    credential_id TEXT REFERENCES repository_credentials(id) ON DELETE SET NULL,
    path_prefix TEXT NOT NULL DEFAULT '',
    include_patterns_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(include_patterns_json)),
    exclude_patterns_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(exclude_patterns_json)),
    allowed_extensions_json TEXT NOT NULL DEFAULT '["sh","py","js","ts"]'
        CHECK (json_valid(allowed_extensions_json)),
    sync_cron_expression TEXT,
    sync_timezone TEXT,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    last_commit_sha TEXT,
    last_synced_at_ms INTEGER,
    created_by_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    deleted_at_ms INTEGER,
    row_version INTEGER NOT NULL DEFAULT 1 CHECK (row_version > 0)
) STRICT;

CREATE INDEX repositories_enabled_idx
    ON repositories(enabled, deleted_at_ms);

CREATE TABLE repository_syncs (
    id TEXT PRIMARY KEY,
    repository_id TEXT NOT NULL REFERENCES repositories(id) ON DELETE CASCADE,
    status TEXT NOT NULL
        CHECK (status IN ('queued', 'running', 'succeeded', 'failed', 'cancelled')),
    trigger_type TEXT NOT NULL
        CHECK (trigger_type IN ('manual', 'scheduled', 'import')),
    requested_by_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    previous_commit_sha TEXT,
    resolved_commit_sha TEXT,
    summary_json TEXT CHECK (summary_json IS NULL OR json_valid(summary_json)),
    error_code TEXT,
    error_message TEXT,
    queued_at_ms INTEGER NOT NULL,
    started_at_ms INTEGER,
    finished_at_ms INTEGER
) STRICT;

CREATE INDEX repository_syncs_repo_time_idx
    ON repository_syncs(repository_id, queued_at_ms DESC);

CREATE TABLE scripts (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    name_normalized TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    language TEXT NOT NULL
        CHECK (language IN ('shell', 'python', 'javascript', 'typescript')),
    runtime_profile_id TEXT NOT NULL REFERENCES runtime_profiles(id) ON DELETE RESTRICT,
    source_kind TEXT NOT NULL
        CHECK (source_kind IN ('local', 'git', 'qinglong_import')),
    repository_id TEXT REFERENCES repositories(id) ON DELETE SET NULL,
    repository_path TEXT,
    active_version_id TEXT,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    created_by_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    deleted_at_ms INTEGER,
    row_version INTEGER NOT NULL DEFAULT 1 CHECK (row_version > 0),
    CHECK (
        (source_kind = 'git' AND repository_id IS NOT NULL AND repository_path IS NOT NULL)
        OR
        (source_kind <> 'git' AND repository_id IS NULL)
    )
) STRICT;

CREATE UNIQUE INDEX scripts_name_active_uq
    ON scripts(name_normalized)
    WHERE deleted_at_ms IS NULL;

CREATE UNIQUE INDEX scripts_repo_path_active_uq
    ON scripts(repository_id, repository_path)
    WHERE repository_id IS NOT NULL AND deleted_at_ms IS NULL;

CREATE INDEX scripts_language_enabled_idx
    ON scripts(language, enabled, deleted_at_ms);

CREATE TABLE script_versions (
    id TEXT PRIMARY KEY,
    script_id TEXT NOT NULL REFERENCES scripts(id) ON DELETE CASCADE,
    version_number INTEGER NOT NULL CHECK (version_number > 0),
    content TEXT NOT NULL,
    content_sha256 TEXT NOT NULL,
    source_commit_sha TEXT,
    change_summary TEXT NOT NULL DEFAULT '',
    created_by_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at_ms INTEGER NOT NULL,
    UNIQUE (script_id, version_number),
    UNIQUE (script_id, content_sha256)
) STRICT;

CREATE INDEX script_versions_script_time_idx
    ON script_versions(script_id, created_at_ms DESC);

CREATE TABLE tags (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    name_normalized TEXT NOT NULL UNIQUE,
    color TEXT NOT NULL DEFAULT '#64748b',
    created_at_ms INTEGER NOT NULL
) STRICT;

CREATE TABLE script_tags (
    script_id TEXT NOT NULL REFERENCES scripts(id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (script_id, tag_id)
) STRICT;

CREATE TABLE schedules (
    id TEXT PRIMARY KEY,
    script_id TEXT NOT NULL REFERENCES scripts(id) ON DELETE RESTRICT,
    name TEXT NOT NULL,
    name_normalized TEXT NOT NULL,
    cron_expression TEXT NOT NULL,
    cron_kind TEXT NOT NULL DEFAULT 'five_field'
        CHECK (cron_kind IN ('five_field', 'six_field')),
    timezone TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    next_run_at_ms INTEGER,
    last_scheduled_for_ms INTEGER,
    misfire_policy TEXT NOT NULL DEFAULT 'skip'
        CHECK (misfire_policy IN ('skip', 'run_once')),
    concurrency_policy TEXT NOT NULL DEFAULT 'forbid'
        CHECK (concurrency_policy IN ('allow', 'forbid', 'replace')),
    timeout_seconds INTEGER NOT NULL DEFAULT 3600 CHECK (timeout_seconds BETWEEN 1 AND 604800),
    retry_max_attempts INTEGER NOT NULL DEFAULT 1 CHECK (retry_max_attempts BETWEEN 1 AND 20),
    retry_backoff_kind TEXT NOT NULL DEFAULT 'fixed'
        CHECK (retry_backoff_kind IN ('fixed', 'linear', 'exponential')),
    retry_backoff_seconds INTEGER NOT NULL DEFAULT 30 CHECK (retry_backoff_seconds BETWEEN 0 AND 86400),
    jitter_max_seconds INTEGER NOT NULL DEFAULT 0 CHECK (jitter_max_seconds BETWEEN 0 AND 86400),
    network_mode TEXT NOT NULL DEFAULT 'internet'
        CHECK (network_mode IN ('none', 'internet', 'internal')),
    internal_allowlist_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(internal_allowlist_json)),
    command_args_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(command_args_json)),
    created_by_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    deleted_at_ms INTEGER,
    row_version INTEGER NOT NULL DEFAULT 1 CHECK (row_version > 0),
    UNIQUE (script_id, name_normalized)
) STRICT;

CREATE INDEX schedules_due_idx
    ON schedules(next_run_at_ms, id)
    WHERE enabled = 1 AND deleted_at_ms IS NULL;

CREATE INDEX schedules_script_idx
    ON schedules(script_id, deleted_at_ms);

CREATE TABLE environment_variables (
    id TEXT PRIMARY KEY,
    scope_kind TEXT NOT NULL
        CHECK (scope_kind IN ('global', 'script', 'schedule')),
    script_id TEXT REFERENCES scripts(id) ON DELETE CASCADE,
    schedule_id TEXT REFERENCES schedules(id) ON DELETE CASCADE,
    variable_name TEXT NOT NULL,
    variable_name_normalized TEXT NOT NULL,
    encrypted_value BLOB NOT NULL,
    nonce BLOB NOT NULL,
    key_version INTEGER NOT NULL CHECK (key_version > 0),
    is_secret INTEGER NOT NULL DEFAULT 1 CHECK (is_secret IN (0, 1)),
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_by_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    row_version INTEGER NOT NULL DEFAULT 1 CHECK (row_version > 0),
    CHECK (
        (scope_kind = 'global' AND script_id IS NULL AND schedule_id IS NULL)
        OR
        (scope_kind = 'script' AND script_id IS NOT NULL AND schedule_id IS NULL)
        OR
        (scope_kind = 'schedule' AND script_id IS NULL AND schedule_id IS NOT NULL)
    )
) STRICT;

CREATE UNIQUE INDEX environment_variables_global_name_uq
    ON environment_variables(variable_name_normalized)
    WHERE scope_kind = 'global';

CREATE UNIQUE INDEX environment_variables_script_name_uq
    ON environment_variables(script_id, variable_name_normalized)
    WHERE scope_kind = 'script';

CREATE UNIQUE INDEX environment_variables_schedule_name_uq
    ON environment_variables(schedule_id, variable_name_normalized)
    WHERE scope_kind = 'schedule';

CREATE TABLE workers (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    worker_kind TEXT NOT NULL
        CHECK (worker_kind IN ('dedicated', 'per_run_oci')),
    supported_languages_json TEXT NOT NULL CHECK (json_valid(supported_languages_json)),
    labels_json TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(labels_json)),
    capabilities_json TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(capabilities_json)),
    version TEXT NOT NULL,
    token_hash BLOB NOT NULL UNIQUE,
    status TEXT NOT NULL DEFAULT 'online'
        CHECK (status IN ('online', 'draining', 'offline', 'disabled')),
    max_concurrency INTEGER NOT NULL DEFAULT 1 CHECK (max_concurrency BETWEEN 1 AND 128),
    active_run_count INTEGER NOT NULL DEFAULT 0 CHECK (active_run_count >= 0),
    last_heartbeat_at_ms INTEGER,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
) STRICT;

CREATE INDEX workers_status_heartbeat_idx
    ON workers(status, last_heartbeat_at_ms);

CREATE TABLE runs (
    id TEXT PRIMARY KEY,
    schedule_id TEXT REFERENCES schedules(id) ON DELETE SET NULL,
    script_id TEXT NOT NULL REFERENCES scripts(id) ON DELETE RESTRICT,
    script_version_id TEXT NOT NULL REFERENCES script_versions(id) ON DELETE RESTRICT,
    runtime_profile_id TEXT NOT NULL REFERENCES runtime_profiles(id) ON DELETE RESTRICT,
    trigger_type TEXT NOT NULL
        CHECK (trigger_type IN ('scheduled', 'manual', 'retry', 'import_validation')),
    triggered_by_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    parent_run_id TEXT REFERENCES runs(id) ON DELETE SET NULL,
    scheduled_for_ms INTEGER,
    status TEXT NOT NULL
        CHECK (status IN (
            'queued', 'claimed', 'running', 'succeeded', 'failed',
            'timed_out', 'cancelled', 'skipped'
        )),
    priority INTEGER NOT NULL DEFAULT 0,
    idempotency_key TEXT,
    concurrency_key TEXT NOT NULL,
    network_mode TEXT NOT NULL
        CHECK (network_mode IN ('none', 'internet', 'internal')),
    internal_allowlist_json TEXT NOT NULL DEFAULT '[]'
        CHECK (json_valid(internal_allowlist_json)),
    timeout_seconds INTEGER NOT NULL CHECK (timeout_seconds BETWEEN 1 AND 604800),
    retry_policy_json TEXT NOT NULL CHECK (json_valid(retry_policy_json)),
    resource_limits_json TEXT NOT NULL CHECK (json_valid(resource_limits_json)),
    runtime_snapshot_json TEXT NOT NULL CHECK (json_valid(runtime_snapshot_json)),
    env_snapshot_sha256 TEXT NOT NULL,
    command_args_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(command_args_json)),
    queued_at_ms INTEGER NOT NULL,
    started_at_ms INTEGER,
    finished_at_ms INTEGER,
    final_exit_code INTEGER,
    final_error_code TEXT,
    final_error_message TEXT,
    cancel_requested_at_ms INTEGER,
    cancel_requested_by_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at_ms INTEGER NOT NULL,
    CHECK (
        (trigger_type = 'scheduled' AND schedule_id IS NOT NULL AND scheduled_for_ms IS NOT NULL)
        OR
        trigger_type <> 'scheduled'
    )
) STRICT;

CREATE UNIQUE INDEX runs_schedule_occurrence_uq
    ON runs(schedule_id, scheduled_for_ms)
    WHERE schedule_id IS NOT NULL AND scheduled_for_ms IS NOT NULL;

CREATE UNIQUE INDEX runs_idempotency_uq
    ON runs(idempotency_key)
    WHERE idempotency_key IS NOT NULL;

CREATE INDEX runs_queue_idx
    ON runs(status, priority DESC, queued_at_ms, id)
    WHERE status IN ('queued', 'claimed');

CREATE INDEX runs_script_time_idx
    ON runs(script_id, created_at_ms DESC);

CREATE INDEX runs_schedule_time_idx
    ON runs(schedule_id, created_at_ms DESC);

CREATE TABLE run_attempts (
    id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    attempt_number INTEGER NOT NULL CHECK (attempt_number > 0),
    worker_id TEXT REFERENCES workers(id) ON DELETE SET NULL,
    status TEXT NOT NULL
        CHECK (status IN (
            'queued', 'claimed', 'running', 'succeeded', 'failed',
            'timed_out', 'cancelled', 'lease_expired'
        )),
    lease_token_hash BLOB,
    lease_expires_at_ms INTEGER,
    heartbeat_at_ms INTEGER,
    work_directory_key TEXT,
    executor_instance_id TEXT,
    queued_at_ms INTEGER NOT NULL,
    claimed_at_ms INTEGER,
    started_at_ms INTEGER,
    finished_at_ms INTEGER,
    exit_code INTEGER,
    error_code TEXT,
    error_message TEXT,
    UNIQUE (run_id, attempt_number)
) STRICT;

CREATE INDEX run_attempts_lease_idx
    ON run_attempts(status, lease_expires_at_ms)
    WHERE status IN ('claimed', 'running');

CREATE INDEX run_attempts_worker_idx
    ON run_attempts(worker_id, status, heartbeat_at_ms);

CREATE TABLE run_logs (
    run_attempt_id TEXT PRIMARY KEY REFERENCES run_attempts(id) ON DELETE CASCADE,
    storage_kind TEXT NOT NULL DEFAULT 'filesystem'
        CHECK (storage_kind IN ('filesystem', 's3')),
    storage_key TEXT NOT NULL,
    next_sequence INTEGER NOT NULL DEFAULT 1 CHECK (next_sequence > 0),
    byte_count INTEGER NOT NULL DEFAULT 0 CHECK (byte_count >= 0),
    line_count INTEGER NOT NULL DEFAULT 0 CHECK (line_count >= 0),
    truncated INTEGER NOT NULL DEFAULT 0 CHECK (truncated IN (0, 1)),
    sha256 TEXT,
    updated_at_ms INTEGER NOT NULL
) STRICT;

CREATE TABLE notification_channels (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    name_normalized TEXT NOT NULL UNIQUE,
    channel_kind TEXT NOT NULL
        CHECK (channel_kind IN ('webhook')),
    encrypted_config BLOB NOT NULL,
    nonce BLOB NOT NULL,
    key_version INTEGER NOT NULL CHECK (key_version > 0),
    event_filter_json TEXT NOT NULL CHECK (json_valid(event_filter_json)),
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    created_by_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    row_version INTEGER NOT NULL DEFAULT 1 CHECK (row_version > 0)
) STRICT;

CREATE TABLE notification_deliveries (
    id TEXT PRIMARY KEY,
    channel_id TEXT NOT NULL REFERENCES notification_channels(id) ON DELETE CASCADE,
    run_id TEXT REFERENCES runs(id) ON DELETE SET NULL,
    event_kind TEXT NOT NULL,
    status TEXT NOT NULL
        CHECK (status IN ('queued', 'sending', 'succeeded', 'failed', 'discarded')),
    attempt_number INTEGER NOT NULL DEFAULT 1 CHECK (attempt_number > 0),
    next_attempt_at_ms INTEGER,
    response_status INTEGER,
    error_message TEXT,
    created_at_ms INTEGER NOT NULL,
    finished_at_ms INTEGER
) STRICT;

CREATE INDEX notification_deliveries_due_idx
    ON notification_deliveries(status, next_attempt_at_ms)
    WHERE status IN ('queued', 'failed');

CREATE TABLE import_jobs (
    id TEXT PRIMARY KEY,
    import_kind TEXT NOT NULL CHECK (import_kind = 'qinglong'),
    source_fingerprint TEXT NOT NULL,
    status TEXT NOT NULL
        CHECK (status IN ('analyzing', 'ready', 'applying', 'succeeded', 'failed', 'cancelled')),
    requested_by_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    dry_run_report_json TEXT CHECK (dry_run_report_json IS NULL OR json_valid(dry_run_report_json)),
    object_mapping_json TEXT CHECK (object_mapping_json IS NULL OR json_valid(object_mapping_json)),
    error_message TEXT,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    applied_at_ms INTEGER
) STRICT;

CREATE INDEX import_jobs_source_idx
    ON import_jobs(source_fingerprint, created_at_ms DESC);

CREATE TABLE audit_events (
    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    occurred_at_ms INTEGER NOT NULL,
    actor_type TEXT NOT NULL
        CHECK (actor_type IN ('user', 'worker', 'system')),
    actor_id TEXT,
    action TEXT NOT NULL,
    target_type TEXT NOT NULL,
    target_id TEXT,
    result TEXT NOT NULL CHECK (result IN ('success', 'failure', 'denied')),
    source_ip TEXT,
    user_agent TEXT,
    request_id TEXT,
    metadata_json TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(metadata_json)),
    previous_event_hash TEXT,
    event_hash TEXT NOT NULL UNIQUE
) STRICT;

CREATE INDEX audit_events_time_idx
    ON audit_events(occurred_at_ms DESC, sequence DESC);

CREATE INDEX audit_events_actor_idx
    ON audit_events(actor_type, actor_id, occurred_at_ms DESC);

CREATE INDEX audit_events_target_idx
    ON audit_events(target_type, target_id, occurred_at_ms DESC);

CREATE INDEX audit_events_action_idx
    ON audit_events(action, occurred_at_ms DESC);

CREATE TABLE idempotency_records (
    idempotency_key TEXT PRIMARY KEY,
    user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    method TEXT NOT NULL,
    route_fingerprint TEXT NOT NULL,
    request_sha256 TEXT NOT NULL,
    response_status INTEGER,
    response_body_json TEXT CHECK (response_body_json IS NULL OR json_valid(response_body_json)),
    created_at_ms INTEGER NOT NULL,
    expires_at_ms INTEGER NOT NULL
) STRICT;

CREATE INDEX idempotency_records_expiry_idx
    ON idempotency_records(expires_at_ms);

CREATE TABLE backup_jobs (
    id TEXT PRIMARY KEY,
    status TEXT NOT NULL
        CHECK (status IN ('queued', 'running', 'succeeded', 'failed')),
    storage_key TEXT,
    manifest_json TEXT CHECK (manifest_json IS NULL OR json_valid(manifest_json)),
    requested_by_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at_ms INTEGER NOT NULL,
    started_at_ms INTEGER,
    finished_at_ms INTEGER,
    error_message TEXT
) STRICT;

CREATE TABLE app_settings (
    setting_key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL CHECK (json_valid(value_json)),
    updated_by_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    updated_at_ms INTEGER NOT NULL,
    row_version INTEGER NOT NULL DEFAULT 1 CHECK (row_version > 0)
) STRICT;

CREATE TRIGGER script_active_version_belongs_to_script_insert
BEFORE INSERT ON scripts
WHEN NEW.active_version_id IS NOT NULL
BEGIN
    SELECT CASE
        WHEN NOT EXISTS (
            SELECT 1
            FROM script_versions
            WHERE id = NEW.active_version_id AND script_id = NEW.id
        )
        THEN RAISE(ABORT, 'active script version does not belong to script')
    END;
END;

CREATE TRIGGER script_active_version_belongs_to_script_update
BEFORE UPDATE OF active_version_id ON scripts
WHEN NEW.active_version_id IS NOT NULL
BEGIN
    SELECT CASE
        WHEN NOT EXISTS (
            SELECT 1
            FROM script_versions
            WHERE id = NEW.active_version_id AND script_id = NEW.id
        )
        THEN RAISE(ABORT, 'active script version does not belong to script')
    END;
END;
