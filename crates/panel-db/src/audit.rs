use panel_core::Permission;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::{FromRow, SqliteConnection};
use uuid::Uuid;

use crate::{Database, DatabaseError, Result, begin_immediate, finish_transaction};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AuditActorType {
    User,
    Worker,
    System,
}

impl AuditActorType {
    fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Worker => "worker",
            Self::System => "system",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AuditResult {
    Success,
    Failure,
    Denied,
}

impl AuditResult {
    fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Failure => "failure",
            Self::Denied => "denied",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AuditEventInput {
    pub occurred_at_ms: i64,
    pub actor_type: AuditActorType,
    pub actor_id: Option<String>,
    pub action: String,
    pub target_type: String,
    pub target_id: Option<String>,
    pub result: AuditResult,
    pub source_ip: Option<String>,
    pub user_agent: Option<String>,
    pub request_id: Option<String>,
    pub metadata: Value,
}

impl AuditEventInput {
    pub fn system(
        occurred_at_ms: i64,
        action: impl Into<String>,
        target_type: impl Into<String>,
        target_id: impl Into<String>,
        metadata: Value,
    ) -> Self {
        Self {
            occurred_at_ms,
            actor_type: AuditActorType::System,
            actor_id: None,
            action: action.into(),
            target_type: target_type.into(),
            target_id: Some(target_id.into()),
            result: AuditResult::Success,
            source_ip: None,
            user_agent: None,
            request_id: None,
            metadata,
        }
    }

    pub fn user(
        occurred_at_ms: i64,
        actor_id: impl Into<String>,
        action: impl Into<String>,
        target_type: impl Into<String>,
        target_id: impl Into<String>,
        metadata: Value,
    ) -> Self {
        Self {
            occurred_at_ms,
            actor_type: AuditActorType::User,
            actor_id: Some(actor_id.into()),
            action: action.into(),
            target_type: target_type.into(),
            target_id: Some(target_id.into()),
            result: AuditResult::Success,
            source_ip: None,
            user_agent: None,
            request_id: None,
            metadata,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditVerification {
    pub valid: bool,
    pub events_checked: u64,
    pub first_invalid_sequence: Option<i64>,
}

impl Database {
    pub async fn append_audit_event(&self, input: AuditEventInput) -> Result<()> {
        let mut connection = self.pool.acquire().await?;
        begin_immediate(&mut connection).await?;
        let result = append_audit_event_in_transaction(&mut connection, input).await;
        finish_transaction(&mut connection, result).await
    }

    pub async fn verify_audit_chain(&self) -> Result<AuditVerification> {
        let rows = sqlx::query_as::<_, AuditEventRow>(
            r#"
            SELECT
                sequence, id, occurred_at_ms, actor_type, actor_id, action,
                target_type, target_id, result, source_ip, user_agent, request_id,
                metadata_json, previous_event_hash, event_hash
            FROM audit_events
            ORDER BY sequence
            "#,
        )
        .fetch_all(&self.pool)
        .await?;
        let mut expected_previous: Option<String> = None;
        let mut checked = 0_u64;
        for row in rows {
            checked += 1;
            if row.previous_event_hash != expected_previous {
                return Ok(AuditVerification {
                    valid: false,
                    events_checked: checked,
                    first_invalid_sequence: Some(row.sequence),
                });
            }
            let metadata = match serde_json::from_str::<Value>(&row.metadata_json) {
                Ok(metadata) => metadata,
                Err(_) => {
                    return Ok(AuditVerification {
                        valid: false,
                        events_checked: checked,
                        first_invalid_sequence: Some(row.sequence),
                    });
                }
            };
            let canonical = canonical_event(CanonicalAuditEvent {
                id: &row.id,
                occurred_at_ms: row.occurred_at_ms,
                actor_type: &row.actor_type,
                actor_id: row.actor_id.as_deref(),
                action: &row.action,
                target_type: &row.target_type,
                target_id: row.target_id.as_deref(),
                result: &row.result,
                source_ip: row.source_ip.as_deref(),
                user_agent: row.user_agent.as_deref(),
                request_id: row.request_id.as_deref(),
                metadata: &metadata,
            })?;
            let expected_hash = event_hash(expected_previous.as_deref(), canonical.as_bytes());
            if expected_hash != row.event_hash {
                return Ok(AuditVerification {
                    valid: false,
                    events_checked: checked,
                    first_invalid_sequence: Some(row.sequence),
                });
            }
            expected_previous = Some(row.event_hash);
        }
        Ok(AuditVerification {
            valid: true,
            events_checked: checked,
            first_invalid_sequence: None,
        })
    }

    pub async fn permissions_for_user(&self, user_id: &str) -> Result<Vec<Permission>> {
        let keys = sqlx::query_scalar::<_, String>(
            r#"
            SELECT DISTINCT permission.permission_key
            FROM user_roles
            JOIN role_permissions USING (role_id)
            JOIN permissions AS permission ON permission.id = role_permissions.permission_id
            WHERE user_roles.user_id = ?
            ORDER BY permission.permission_key
            "#,
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        keys.into_iter()
            .map(|key| Permission::try_from(key.as_str()).map_err(DatabaseError::InvalidState))
            .collect()
    }
}

pub(crate) async fn append_audit_event_in_transaction(
    connection: &mut SqliteConnection,
    input: AuditEventInput,
) -> Result<()> {
    if !input.metadata.is_object() {
        return Err(DatabaseError::InvalidState(
            "audit metadata must be a JSON object".into(),
        ));
    }
    let previous_event_hash = sqlx::query_scalar::<_, String>(
        "SELECT event_hash FROM audit_events ORDER BY sequence DESC LIMIT 1",
    )
    .fetch_optional(&mut *connection)
    .await?;
    let id = Uuid::now_v7().to_string();
    let canonical = canonical_event(CanonicalAuditEvent {
        id: &id,
        occurred_at_ms: input.occurred_at_ms,
        actor_type: input.actor_type.as_str(),
        actor_id: input.actor_id.as_deref(),
        action: &input.action,
        target_type: &input.target_type,
        target_id: input.target_id.as_deref(),
        result: input.result.as_str(),
        source_ip: input.source_ip.as_deref(),
        user_agent: input.user_agent.as_deref(),
        request_id: input.request_id.as_deref(),
        metadata: &input.metadata,
    })?;
    let event_hash = event_hash(previous_event_hash.as_deref(), canonical.as_bytes());
    sqlx::query(
        r#"
        INSERT INTO audit_events (
            id, occurred_at_ms, actor_type, actor_id, action, target_type, target_id,
            result, source_ip, user_agent, request_id, metadata_json,
            previous_event_hash, event_hash
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(id)
    .bind(input.occurred_at_ms)
    .bind(input.actor_type.as_str())
    .bind(input.actor_id)
    .bind(input.action)
    .bind(input.target_type)
    .bind(input.target_id)
    .bind(input.result.as_str())
    .bind(input.source_ip)
    .bind(input.user_agent)
    .bind(input.request_id)
    .bind(input.metadata.to_string())
    .bind(previous_event_hash)
    .bind(event_hash)
    .execute(connection)
    .await?;
    Ok(())
}

#[derive(Serialize)]
struct CanonicalAuditEvent<'a> {
    id: &'a str,
    occurred_at_ms: i64,
    actor_type: &'a str,
    actor_id: Option<&'a str>,
    action: &'a str,
    target_type: &'a str,
    target_id: Option<&'a str>,
    result: &'a str,
    source_ip: Option<&'a str>,
    user_agent: Option<&'a str>,
    request_id: Option<&'a str>,
    metadata: &'a Value,
}

fn canonical_event(event: CanonicalAuditEvent<'_>) -> Result<String> {
    serde_json::to_string(&event).map_err(DatabaseError::Json)
}

fn event_hash(previous_event_hash: Option<&str>, canonical: &[u8]) -> String {
    let mut hasher = Sha256::new();
    if let Some(previous_event_hash) = previous_event_hash {
        hasher.update(previous_event_hash.as_bytes());
    }
    hasher.update(canonical);
    format!("{:x}", hasher.finalize())
}

#[derive(Debug, FromRow)]
struct AuditEventRow {
    sequence: i64,
    id: String,
    occurred_at_ms: i64,
    actor_type: String,
    actor_id: Option<String>,
    action: String,
    target_type: String,
    target_id: Option<String>,
    result: String,
    source_ip: Option<String>,
    user_agent: Option<String>,
    request_id: Option<String>,
    metadata_json: String,
    previous_event_hash: Option<String>,
    event_hash: String,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    async fn database() -> Database {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        database.migrate().await.unwrap();
        database
    }

    #[tokio::test]
    async fn audit_writer_builds_a_chain_and_verifier_detects_tampering() {
        let database = database().await;
        database
            .append_audit_event(AuditEventInput::system(
                100,
                "system.start",
                "system",
                "panel",
                json!({"version": "0.1.0"}),
            ))
            .await
            .unwrap();
        database
            .append_audit_event(AuditEventInput::system(
                200,
                "system.check",
                "system",
                "panel",
                json!({"healthy": true}),
            ))
            .await
            .unwrap();

        assert_eq!(
            database.verify_audit_chain().await.unwrap(),
            AuditVerification {
                valid: true,
                events_checked: 2,
                first_invalid_sequence: None,
            }
        );

        sqlx::query(
            "UPDATE audit_events SET metadata_json = '{\"healthy\":false}' WHERE sequence = 2",
        )
        .execute(&database.pool)
        .await
        .unwrap();
        assert_eq!(
            database.verify_audit_chain().await.unwrap(),
            AuditVerification {
                valid: false,
                events_checked: 2,
                first_invalid_sequence: Some(2),
            }
        );
    }
}
