use std::{str::FromStr, time::Duration};

use panel_core::{
    ClaimRunCommand, ClaimedRun, CompleteAttemptCommand, CompletionOutcome, DispatchOutcome,
    DispatchScheduleCommand, RecoveryOutcome, ScriptLanguage, now_ms,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::{
    FromRow, SqliteConnection, SqlitePool,
    migrate::MigrateError,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};
use thiserror::Error;
use uuid::Uuid;

static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

#[derive(Debug, Error)]
pub enum DatabaseError {
    #[error("database error: {0}")]
    Sqlx(#[from] sqlx::Error),
    #[error("migration error: {0}")]
    Migration(#[from] MigrateError),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid state: {0}")]
    InvalidState(String),
}

pub type Result<T> = std::result::Result<T, DatabaseError>;

#[derive(Clone)]
pub struct Database {
    pool: SqlitePool,
}

impl Database {
    pub async fn connect(database_url: &str) -> Result<Self> {
        let options = SqliteConnectOptions::from_str(database_url)?
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(Duration::from_secs(5));
        let max_connections = if database_url.contains(":memory:") {
            1
        } else {
            8
        };
        let pool = SqlitePoolOptions::new()
            .max_connections(max_connections)
            .connect_with(options)
            .await?;
        Ok(Self { pool })
    }

    pub async fn migrate(&self) -> Result<()> {
        MIGRATOR.run(&self.pool).await?;
        Ok(())
    }

    pub async fn health_check(&self) -> Result<()> {
        sqlx::query("SELECT 1").execute(&self.pool).await?;
        Ok(())
    }

    pub async fn upsert_worker(
        &self,
        worker_id: Uuid,
        name: &str,
        supported_languages: &[ScriptLanguage],
        token_material: &str,
    ) -> Result<()> {
        let timestamp = now_ms();
        let languages = supported_languages
            .iter()
            .map(|language| language.as_str())
            .collect::<Vec<_>>();
        let token_hash =
            Sha256::digest(format!("{}:{token_material}", worker_id).as_bytes()).to_vec();
        sqlx::query(
            r#"
            INSERT INTO workers (
                id, name, worker_kind, supported_languages_json, version,
                token_hash, status, max_concurrency, active_run_count,
                last_heartbeat_at_ms, created_at_ms, updated_at_ms
            ) VALUES (?, ?, 'dedicated', ?, ?, ?, 'online', 1, 0, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                supported_languages_json = excluded.supported_languages_json,
                version = excluded.version,
                token_hash = excluded.token_hash,
                status = CASE
                    WHEN workers.status = 'disabled' THEN workers.status
                    ELSE 'online'
                END,
                last_heartbeat_at_ms = excluded.last_heartbeat_at_ms,
                updated_at_ms = excluded.updated_at_ms
            "#,
        )
        .bind(worker_id.to_string())
        .bind(name)
        .bind(serde_json::to_string(&languages)?)
        .bind(env!("CARGO_PKG_VERSION"))
        .bind(token_hash)
        .bind(timestamp)
        .bind(timestamp)
        .bind(timestamp)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn dispatch_schedule(
        &self,
        command: DispatchScheduleCommand,
    ) -> Result<DispatchOutcome> {
        self.dispatch_schedule_at(command, now_ms()).await
    }

    pub async fn dispatch_schedule_at(
        &self,
        command: DispatchScheduleCommand,
        current_time_ms: i64,
    ) -> Result<DispatchOutcome> {
        if command.next_run_at_ms <= command.scheduled_for_ms {
            return Err(DatabaseError::InvalidState(
                "next_run_at_ms must be after scheduled_for_ms".into(),
            ));
        }

        let mut connection = self.pool.acquire().await?;
        begin_immediate(&mut connection).await?;
        let result = self
            .dispatch_schedule_in_transaction(&mut connection, command, current_time_ms)
            .await;
        finish_transaction(&mut connection, result).await
    }

    async fn dispatch_schedule_in_transaction(
        &self,
        connection: &mut SqliteConnection,
        command: DispatchScheduleCommand,
        current_time_ms: i64,
    ) -> Result<DispatchOutcome> {
        let schedule_id = command.schedule_id.to_string();
        if let Some(existing_run_id) = sqlx::query_scalar::<_, String>(
            "SELECT id FROM runs WHERE schedule_id = ? AND scheduled_for_ms = ?",
        )
        .bind(&schedule_id)
        .bind(command.scheduled_for_ms)
        .fetch_optional(&mut *connection)
        .await?
        {
            return Ok(DispatchOutcome::AlreadyDispatched {
                run_id: parse_uuid(&existing_run_id, "run")?,
            });
        }

        if command.scheduled_for_ms > current_time_ms {
            return Ok(DispatchOutcome::NotDue);
        }

        let schedule = sqlx::query_as::<_, DispatchScheduleRow>(
            r#"
            SELECT
                schedule.id,
                schedule.script_id,
                script.runtime_profile_id,
                schedule.next_run_at_ms,
                schedule.network_mode,
                schedule.command_args_json,
                script.active_version_id,
                runtime.name AS runtime_name,
                runtime.language,
                runtime.image_reference,
                runtime.image_digest,
                runtime.entrypoint_json,
                runtime.default_args_json
            FROM schedules AS schedule
            JOIN scripts AS script ON script.id = schedule.script_id
            JOIN runtime_profiles AS runtime ON runtime.id = script.runtime_profile_id
            WHERE schedule.id = ?
              AND schedule.enabled = 1
              AND schedule.deleted_at_ms IS NULL
              AND script.enabled = 1
              AND script.deleted_at_ms IS NULL
            "#,
        )
        .bind(&schedule_id)
        .fetch_optional(&mut *connection)
        .await?;

        let Some(schedule) = schedule else {
            return Ok(DispatchOutcome::NotDue);
        };
        if schedule.next_run_at_ms != Some(command.scheduled_for_ms) {
            return Ok(DispatchOutcome::NotDue);
        }

        let script_version_id = schedule.active_version_id.ok_or_else(|| {
            DatabaseError::InvalidState("scheduled script has no active version".into())
        })?;
        let run_id = Uuid::now_v7();
        let runtime_snapshot = json!({
            "profile_id": schedule.runtime_profile_id,
            "name": schedule.runtime_name,
            "language": schedule.language,
            "image_reference": schedule.image_reference,
            "image_digest": schedule.image_digest,
            "entrypoint": serde_json::from_str::<serde_json::Value>(&schedule.entrypoint_json)?,
            "default_args": serde_json::from_str::<serde_json::Value>(&schedule.default_args_json)?,
        });
        let env_snapshot_sha256 = digest_hex(b"[]");

        sqlx::query(
            r#"
            INSERT INTO runs (
                id, schedule_id, script_id, script_version_id, runtime_profile_id,
                trigger_type, scheduled_for_ms, status, concurrency_key, network_mode,
                runtime_snapshot_json, env_snapshot_sha256, command_args_json,
                queued_at_ms, created_at_ms
            ) VALUES (?, ?, ?, ?, ?, 'scheduled', ?, 'queued', ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(run_id.to_string())
        .bind(&schedule.id)
        .bind(&schedule.script_id)
        .bind(script_version_id)
        .bind(&schedule.runtime_profile_id)
        .bind(command.scheduled_for_ms)
        .bind(format!("schedule:{}", schedule.id))
        .bind(&schedule.network_mode)
        .bind(runtime_snapshot.to_string())
        .bind(env_snapshot_sha256)
        .bind(&schedule.command_args_json)
        .bind(current_time_ms)
        .bind(current_time_ms)
        .execute(&mut *connection)
        .await?;

        let updated = sqlx::query(
            r#"
            UPDATE schedules
            SET last_scheduled_for_ms = ?,
                next_run_at_ms = ?,
                updated_at_ms = ?,
                row_version = row_version + 1
            WHERE id = ? AND next_run_at_ms = ?
            "#,
        )
        .bind(command.scheduled_for_ms)
        .bind(command.next_run_at_ms)
        .bind(current_time_ms)
        .bind(&schedule.id)
        .bind(command.scheduled_for_ms)
        .execute(&mut *connection)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(DatabaseError::InvalidState(
                "schedule changed while dispatching".into(),
            ));
        }

        append_audit_event(
            connection,
            current_time_ms,
            "scheduler.dispatch",
            "run",
            &run_id.to_string(),
            json!({
                "schedule_id": schedule.id,
                "scheduled_for_ms": command.scheduled_for_ms,
            }),
        )
        .await?;

        Ok(DispatchOutcome::Enqueued { run_id })
    }

    pub async fn claim_run(&self, command: ClaimRunCommand) -> Result<Option<ClaimedRun>> {
        self.claim_run_at(command, now_ms()).await
    }

    pub async fn claim_run_at(
        &self,
        command: ClaimRunCommand,
        current_time_ms: i64,
    ) -> Result<Option<ClaimedRun>> {
        if command.lease_duration_ms <= 0 {
            return Err(DatabaseError::InvalidState(
                "lease_duration_ms must be positive".into(),
            ));
        }
        let mut connection = self.pool.acquire().await?;
        begin_immediate(&mut connection).await?;
        let result = self
            .claim_run_in_transaction(&mut connection, command, current_time_ms)
            .await;
        finish_transaction(&mut connection, result).await
    }

    async fn claim_run_in_transaction(
        &self,
        connection: &mut SqliteConnection,
        command: ClaimRunCommand,
        current_time_ms: i64,
    ) -> Result<Option<ClaimedRun>> {
        let worker_id = command.worker_id.to_string();
        let worker = sqlx::query_as::<_, WorkerRow>(
            r#"
            SELECT id, supported_languages_json, status, max_concurrency, active_run_count
            FROM workers
            WHERE id = ?
            "#,
        )
        .bind(&worker_id)
        .fetch_optional(&mut *connection)
        .await?
        .ok_or_else(|| DatabaseError::InvalidState("worker does not exist".into()))?;

        if worker.status != "online" || worker.active_run_count >= worker.max_concurrency {
            return Ok(None);
        }
        let supported_languages: Vec<String> =
            serde_json::from_str(&worker.supported_languages_json)?;

        let candidates = sqlx::query_as::<_, ClaimCandidateRow>(
            r#"
            SELECT
                run.id,
                script.language,
                run.runtime_snapshot_json,
                run.command_args_json
            FROM runs AS run
            JOIN scripts AS script ON script.id = run.script_id
            LEFT JOIN schedules AS schedule ON schedule.id = run.schedule_id
            WHERE run.status = 'queued'
              AND (
                run.schedule_id IS NULL
                OR schedule.concurrency_policy = 'allow'
                OR NOT EXISTS (
                    SELECT 1
                    FROM runs AS active
                    WHERE active.concurrency_key = run.concurrency_key
                      AND active.id <> run.id
                      AND active.status IN ('claimed', 'running')
                )
              )
            ORDER BY run.priority DESC, run.queued_at_ms, run.id
            LIMIT 64
            "#,
        )
        .fetch_all(&mut *connection)
        .await?;
        let Some(candidate) = candidates.into_iter().find(|candidate| {
            supported_languages
                .iter()
                .any(|item| item == &candidate.language)
        }) else {
            return Ok(None);
        };

        let attempt_number = sqlx::query_scalar::<_, i64>(
            "SELECT COALESCE(MAX(attempt_number), 0) + 1 FROM run_attempts WHERE run_id = ?",
        )
        .bind(&candidate.id)
        .fetch_one(&mut *connection)
        .await?;
        let attempt_id = Uuid::now_v7();
        let lease_token = Uuid::now_v7().to_string();
        let lease_token_hash = Sha256::digest(lease_token.as_bytes()).to_vec();
        let lease_expires_at_ms = current_time_ms + command.lease_duration_ms;

        let claimed = sqlx::query(
            r#"
            UPDATE runs
            SET status = 'running', started_at_ms = COALESCE(started_at_ms, ?)
            WHERE id = ? AND status = 'queued'
            "#,
        )
        .bind(current_time_ms)
        .bind(&candidate.id)
        .execute(&mut *connection)
        .await?;
        if claimed.rows_affected() != 1 {
            return Err(DatabaseError::InvalidState(
                "run changed while being claimed".into(),
            ));
        }

        sqlx::query(
            r#"
            INSERT INTO run_attempts (
                id, run_id, attempt_number, worker_id, status, lease_token_hash,
                lease_expires_at_ms, heartbeat_at_ms, queued_at_ms, claimed_at_ms, started_at_ms
            ) VALUES (?, ?, ?, ?, 'running', ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(attempt_id.to_string())
        .bind(&candidate.id)
        .bind(attempt_number)
        .bind(&worker.id)
        .bind(lease_token_hash)
        .bind(lease_expires_at_ms)
        .bind(current_time_ms)
        .bind(current_time_ms)
        .bind(current_time_ms)
        .bind(current_time_ms)
        .execute(&mut *connection)
        .await?;

        sqlx::query(
            r#"
            UPDATE workers
            SET active_run_count = active_run_count + 1,
                last_heartbeat_at_ms = ?,
                updated_at_ms = ?
            WHERE id = ?
            "#,
        )
        .bind(current_time_ms)
        .bind(current_time_ms)
        .bind(&worker.id)
        .execute(&mut *connection)
        .await?;

        Ok(Some(ClaimedRun {
            run_id: parse_uuid(&candidate.id, "run")?,
            attempt_id,
            attempt_number,
            lease_token,
            lease_expires_at_ms,
            language: ScriptLanguage::try_from(candidate.language.as_str())
                .map_err(DatabaseError::InvalidState)?,
            runtime_snapshot: serde_json::from_str(&candidate.runtime_snapshot_json)?,
            command_args: serde_json::from_str(&candidate.command_args_json)?,
        }))
    }

    pub async fn complete_attempt(
        &self,
        command: CompleteAttemptCommand,
    ) -> Result<CompletionOutcome> {
        self.complete_attempt_at(command, now_ms()).await
    }

    pub async fn complete_attempt_at(
        &self,
        command: CompleteAttemptCommand,
        current_time_ms: i64,
    ) -> Result<CompletionOutcome> {
        let mut connection = self.pool.acquire().await?;
        begin_immediate(&mut connection).await?;
        let result = self
            .complete_attempt_in_transaction(&mut connection, command, current_time_ms)
            .await;
        finish_transaction(&mut connection, result).await
    }

    async fn complete_attempt_in_transaction(
        &self,
        connection: &mut SqliteConnection,
        command: CompleteAttemptCommand,
        current_time_ms: i64,
    ) -> Result<CompletionOutcome> {
        let attempt = sqlx::query_as::<_, AttemptRow>(
            r#"
            SELECT id, run_id, worker_id, lease_token_hash, status
            FROM run_attempts
            WHERE id = ?
            "#,
        )
        .bind(command.attempt_id.to_string())
        .fetch_optional(&mut *connection)
        .await?
        .ok_or_else(|| DatabaseError::InvalidState("attempt does not exist".into()))?;
        let worker_id = command.worker_id.to_string();
        if attempt.worker_id.as_deref() != Some(worker_id.as_str()) {
            return Err(DatabaseError::InvalidState(
                "attempt belongs to another worker".into(),
            ));
        }
        if !matches!(attempt.status.as_str(), "claimed" | "running") {
            return Err(DatabaseError::InvalidState(
                "attempt is already terminal".into(),
            ));
        }
        let supplied_hash = Sha256::digest(command.lease_token.as_bytes()).to_vec();
        if attempt.lease_token_hash.as_deref() != Some(supplied_hash.as_slice()) {
            return Err(DatabaseError::InvalidState("lease token is invalid".into()));
        }

        let (status, run_status) = if command.exit_code == 0 {
            ("succeeded", "succeeded")
        } else {
            ("failed", "failed")
        };
        sqlx::query(
            r#"
            UPDATE run_attempts
            SET status = ?, finished_at_ms = ?, exit_code = ?
            WHERE id = ?
            "#,
        )
        .bind(status)
        .bind(current_time_ms)
        .bind(command.exit_code)
        .bind(&attempt.id)
        .execute(&mut *connection)
        .await?;
        sqlx::query(
            r#"
            UPDATE runs
            SET status = ?, finished_at_ms = ?, final_exit_code = ?
            WHERE id = ?
            "#,
        )
        .bind(run_status)
        .bind(current_time_ms)
        .bind(command.exit_code)
        .bind(&attempt.run_id)
        .execute(&mut *connection)
        .await?;
        if let Some(worker_id) = &attempt.worker_id {
            decrement_worker(connection, worker_id, current_time_ms).await?;
        }

        Ok(CompletionOutcome {
            run_id: parse_uuid(&attempt.run_id, "run")?,
            status: run_status.to_owned(),
        })
    }

    pub async fn heartbeat_worker(&self, worker_id: Uuid) -> Result<()> {
        let timestamp = now_ms();
        let updated = sqlx::query(
            r#"
            UPDATE workers
            SET last_heartbeat_at_ms = ?, updated_at_ms = ?
            WHERE id = ? AND status <> 'disabled'
            "#,
        )
        .bind(timestamp)
        .bind(timestamp)
        .bind(worker_id.to_string())
        .execute(&self.pool)
        .await?;
        if updated.rows_affected() != 1 {
            return Err(DatabaseError::InvalidState(
                "worker does not exist or is disabled".into(),
            ));
        }
        Ok(())
    }

    pub async fn recover_expired_leases(&self) -> Result<RecoveryOutcome> {
        self.recover_expired_leases_at(now_ms()).await
    }

    pub async fn recover_expired_leases_at(&self, current_time_ms: i64) -> Result<RecoveryOutcome> {
        let mut connection = self.pool.acquire().await?;
        begin_immediate(&mut connection).await?;
        let result = self
            .recover_expired_leases_in_transaction(&mut connection, current_time_ms)
            .await;
        finish_transaction(&mut connection, result).await
    }

    async fn recover_expired_leases_in_transaction(
        &self,
        connection: &mut SqliteConnection,
        current_time_ms: i64,
    ) -> Result<RecoveryOutcome> {
        let attempts = sqlx::query_as::<_, ExpiredAttemptRow>(
            r#"
            SELECT id, run_id, worker_id
            FROM run_attempts
            WHERE status IN ('claimed', 'running')
              AND lease_expires_at_ms < ?
            "#,
        )
        .bind(current_time_ms)
        .fetch_all(&mut *connection)
        .await?;

        for attempt in &attempts {
            sqlx::query(
                r#"
                UPDATE run_attempts
                SET status = 'lease_expired',
                    finished_at_ms = ?,
                    error_code = 'lease_expired',
                    error_message = 'worker lease expired before completion'
                WHERE id = ?
                "#,
            )
            .bind(current_time_ms)
            .bind(&attempt.id)
            .execute(&mut *connection)
            .await?;
            sqlx::query("UPDATE runs SET status = 'queued', started_at_ms = NULL WHERE id = ?")
                .bind(&attempt.run_id)
                .execute(&mut *connection)
                .await?;
            if let Some(worker_id) = &attempt.worker_id {
                decrement_worker(connection, worker_id, current_time_ms).await?;
            }
        }

        Ok(RecoveryOutcome {
            recovered_attempts: attempts.len() as u64,
        })
    }

    #[cfg(test)]
    fn pool(&self) -> &SqlitePool {
        &self.pool
    }
}

async fn begin_immediate(connection: &mut SqliteConnection) -> Result<()> {
    sqlx::query("BEGIN IMMEDIATE").execute(connection).await?;
    Ok(())
}

async fn finish_transaction<T>(connection: &mut SqliteConnection, result: Result<T>) -> Result<T> {
    match result {
        Ok(value) => {
            sqlx::query("COMMIT").execute(connection).await?;
            Ok(value)
        }
        Err(error) => {
            let _ = sqlx::query("ROLLBACK").execute(connection).await;
            Err(error)
        }
    }
}

async fn decrement_worker(
    connection: &mut SqliteConnection,
    worker_id: &str,
    current_time_ms: i64,
) -> Result<()> {
    sqlx::query(
        r#"
        UPDATE workers
        SET active_run_count = MAX(active_run_count - 1, 0),
            updated_at_ms = ?
        WHERE id = ?
        "#,
    )
    .bind(current_time_ms)
    .bind(worker_id)
    .execute(connection)
    .await?;
    Ok(())
}

async fn append_audit_event(
    connection: &mut SqliteConnection,
    occurred_at_ms: i64,
    action: &str,
    target_type: &str,
    target_id: &str,
    metadata: serde_json::Value,
) -> Result<()> {
    let previous_event_hash = sqlx::query_scalar::<_, String>(
        "SELECT event_hash FROM audit_events ORDER BY sequence DESC LIMIT 1",
    )
    .fetch_optional(&mut *connection)
    .await?;
    let canonical = json!({
        "occurred_at_ms": occurred_at_ms,
        "actor_type": "system",
        "action": action,
        "target_type": target_type,
        "target_id": target_id,
        "result": "success",
        "metadata": metadata,
    });
    let mut hasher = Sha256::new();
    if let Some(previous) = &previous_event_hash {
        hasher.update(previous.as_bytes());
    }
    hasher.update(canonical.to_string().as_bytes());
    let event_hash = format!("{:x}", hasher.finalize());
    sqlx::query(
        r#"
        INSERT INTO audit_events (
            id, occurred_at_ms, actor_type, action, target_type, target_id,
            result, metadata_json, previous_event_hash, event_hash
        ) VALUES (?, ?, 'system', ?, ?, ?, 'success', ?, ?, ?)
        "#,
    )
    .bind(Uuid::now_v7().to_string())
    .bind(occurred_at_ms)
    .bind(action)
    .bind(target_type)
    .bind(target_id)
    .bind(canonical["metadata"].to_string())
    .bind(previous_event_hash)
    .bind(event_hash)
    .execute(connection)
    .await?;
    Ok(())
}

fn digest_hex(value: &[u8]) -> String {
    format!("{:x}", Sha256::digest(value))
}

fn parse_uuid(value: &str, resource: &str) -> Result<Uuid> {
    Uuid::parse_str(value)
        .map_err(|error| DatabaseError::InvalidState(format!("invalid {resource} UUID: {error}")))
}

#[derive(Debug, FromRow)]
struct DispatchScheduleRow {
    id: String,
    script_id: String,
    runtime_profile_id: String,
    next_run_at_ms: Option<i64>,
    network_mode: String,
    command_args_json: String,
    active_version_id: Option<String>,
    runtime_name: String,
    language: String,
    image_reference: String,
    image_digest: String,
    entrypoint_json: String,
    default_args_json: String,
}

#[derive(Debug, FromRow)]
struct WorkerRow {
    id: String,
    supported_languages_json: String,
    status: String,
    max_concurrency: i64,
    active_run_count: i64,
}

#[derive(Debug, FromRow)]
struct ClaimCandidateRow {
    id: String,
    language: String,
    runtime_snapshot_json: String,
    command_args_json: String,
}

#[derive(Debug, FromRow)]
struct AttemptRow {
    id: String,
    run_id: String,
    worker_id: Option<String>,
    lease_token_hash: Option<Vec<u8>>,
    status: String,
}

#[derive(Debug, FromRow)]
struct ExpiredAttemptRow {
    id: String,
    run_id: String,
    worker_id: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUNTIME_ID: &str = "018f1000-0000-7000-8000-000000000001";
    const SCRIPT_ID: &str = "018f1000-0000-7000-8000-000000000002";
    const VERSION_ID: &str = "018f1000-0000-7000-8000-000000000003";
    const SCHEDULE_ID: &str = "018f1000-0000-7000-8000-000000000004";
    const WORKER_ID: &str = "018f1000-0000-7000-8000-000000000005";

    async fn database() -> Database {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        database.migrate().await.unwrap();
        seed_fixture(&database).await;
        database
    }

    async fn seed_fixture(database: &Database) {
        sqlx::query(
            r#"
            INSERT INTO runtime_profiles (
                id, name, name_normalized, language, image_reference, image_digest,
                entrypoint_json, default_args_json, is_system, created_at_ms, updated_at_ms
            ) VALUES (?, 'Python', 'python', 'python', 'python:3.13', 'sha256:test',
                      '["python"]', '[]', 1, 1, 1)
            "#,
        )
        .bind(RUNTIME_ID)
        .execute(database.pool())
        .await
        .unwrap();
        sqlx::query(
            r#"
            INSERT INTO scripts (
                id, name, name_normalized, language, runtime_profile_id, source_kind,
                enabled, created_at_ms, updated_at_ms
            ) VALUES (?, 'Fixture', 'fixture', 'python', ?, 'local', 1, 1, 1)
            "#,
        )
        .bind(SCRIPT_ID)
        .bind(RUNTIME_ID)
        .execute(database.pool())
        .await
        .unwrap();
        sqlx::query(
            r#"
            INSERT INTO script_versions (
                id, script_id, version_number, content, content_sha256, created_at_ms
            ) VALUES (?, ?, 1, 'print("ok")', 'fixture-hash', 1)
            "#,
        )
        .bind(VERSION_ID)
        .bind(SCRIPT_ID)
        .execute(database.pool())
        .await
        .unwrap();
        sqlx::query("UPDATE scripts SET active_version_id = ? WHERE id = ?")
            .bind(VERSION_ID)
            .bind(SCRIPT_ID)
            .execute(database.pool())
            .await
            .unwrap();
        sqlx::query(
            r#"
            INSERT INTO schedules (
                id, script_id, name, name_normalized, cron_expression, timezone,
                next_run_at_ms, created_at_ms, updated_at_ms
            ) VALUES (?, ?, 'Every minute', 'every minute', '* * * * *', 'UTC', 1000, 1, 1)
            "#,
        )
        .bind(SCHEDULE_ID)
        .bind(SCRIPT_ID)
        .execute(database.pool())
        .await
        .unwrap();
        sqlx::query(
            r#"
            INSERT INTO workers (
                id, name, worker_kind, supported_languages_json, version, token_hash,
                max_concurrency, created_at_ms, updated_at_ms
            ) VALUES (?, 'fixture-worker', 'dedicated', '["python"]', '0.1.0', X'01', 1, 1, 1)
            "#,
        )
        .bind(WORKER_ID)
        .execute(database.pool())
        .await
        .unwrap();
    }

    fn dispatch_command() -> DispatchScheduleCommand {
        DispatchScheduleCommand {
            schedule_id: Uuid::parse_str(SCHEDULE_ID).unwrap(),
            scheduled_for_ms: 1000,
            next_run_at_ms: 2000,
        }
    }

    #[tokio::test]
    async fn dispatch_is_idempotent_for_a_schedule_occurrence() {
        let database = database().await;
        let first = database
            .dispatch_schedule_at(dispatch_command(), 1000)
            .await
            .unwrap();
        let second = database
            .dispatch_schedule_at(dispatch_command(), 1000)
            .await
            .unwrap();

        let DispatchOutcome::Enqueued { run_id } = first else {
            panic!("first dispatch must enqueue a run");
        };
        assert_eq!(second, DispatchOutcome::AlreadyDispatched { run_id });
        let count = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM runs")
            .fetch_one(database.pool())
            .await
            .unwrap();
        assert_eq!(count, 1);
    }

    #[tokio::test]
    async fn claim_creates_attempt_and_reserves_worker_capacity() {
        let database = database().await;
        database
            .dispatch_schedule_at(dispatch_command(), 1000)
            .await
            .unwrap();
        let command = ClaimRunCommand {
            worker_id: Uuid::parse_str(WORKER_ID).unwrap(),
            lease_duration_ms: 5000,
        };

        let claim = database
            .claim_run_at(command.clone(), 1100)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(claim.attempt_number, 1);
        assert!(
            database
                .claim_run_at(command, 1100)
                .await
                .unwrap()
                .is_none()
        );
        let active =
            sqlx::query_scalar::<_, i64>("SELECT active_run_count FROM workers WHERE id = ?")
                .bind(WORKER_ID)
                .fetch_one(database.pool())
                .await
                .unwrap();
        assert_eq!(active, 1);
    }

    #[tokio::test]
    async fn expired_lease_requeues_run_and_releases_worker() {
        let database = database().await;
        database
            .dispatch_schedule_at(dispatch_command(), 1000)
            .await
            .unwrap();
        database
            .claim_run_at(
                ClaimRunCommand {
                    worker_id: Uuid::parse_str(WORKER_ID).unwrap(),
                    lease_duration_ms: 10,
                },
                1100,
            )
            .await
            .unwrap();

        let outcome = database.recover_expired_leases_at(1111).await.unwrap();
        assert_eq!(outcome.recovered_attempts, 1);
        let status = sqlx::query_scalar::<_, String>("SELECT status FROM runs")
            .fetch_one(database.pool())
            .await
            .unwrap();
        assert_eq!(status, "queued");
        let active =
            sqlx::query_scalar::<_, i64>("SELECT active_run_count FROM workers WHERE id = ?")
                .bind(WORKER_ID)
                .fetch_one(database.pool())
                .await
                .unwrap();
        assert_eq!(active, 0);
    }

    #[tokio::test]
    async fn completion_validates_lease_and_finalizes_run() {
        let database = database().await;
        database
            .dispatch_schedule_at(dispatch_command(), 1000)
            .await
            .unwrap();
        let claim = database
            .claim_run_at(
                ClaimRunCommand {
                    worker_id: Uuid::parse_str(WORKER_ID).unwrap(),
                    lease_duration_ms: 5000,
                },
                1100,
            )
            .await
            .unwrap()
            .unwrap();

        let outcome = database
            .complete_attempt_at(
                CompleteAttemptCommand {
                    worker_id: Uuid::parse_str(WORKER_ID).unwrap(),
                    attempt_id: claim.attempt_id,
                    lease_token: claim.lease_token,
                    exit_code: 0,
                },
                1200,
            )
            .await
            .unwrap();
        assert_eq!(outcome.status, "succeeded");
        let active =
            sqlx::query_scalar::<_, i64>("SELECT active_run_count FROM workers WHERE id = ?")
                .bind(WORKER_ID)
                .fetch_one(database.pool())
                .await
                .unwrap();
        assert_eq!(active, 0);
    }
}
