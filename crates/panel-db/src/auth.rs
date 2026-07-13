use panel_core::Permission;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{FromRow, SqliteConnection};
use uuid::Uuid;

use crate::{
    AuditActorType, AuditEventInput, AuditResult, Database, DatabaseError, Result,
    append_audit_event_in_transaction, begin_immediate, finish_transaction,
};

const ADMIN_ROLE_ID: &str = "018f2000-0000-7000-8000-000000000101";

#[derive(Debug, Clone)]
pub struct CreateFirstAdmin {
    pub username: String,
    pub username_normalized: String,
    pub display_name: String,
    pub email: Option<String>,
    pub email_normalized: Option<String>,
    pub password_hash: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FirstAdmin {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub email: Option<String>,
    pub row_version: i64,
}

#[derive(Debug, Clone)]
pub struct LoginUser {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub email: Option<String>,
    pub password_hash: String,
    pub status: UserStatus,
    pub failed_login_count: i64,
    pub locked_until_ms: Option<i64>,
    pub must_change_password: bool,
    pub row_version: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UserStatus {
    Active,
    Disabled,
    Locked,
}

impl UserStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Disabled => "disabled",
            Self::Locked => "locked",
        }
    }
}

impl TryFrom<&str> for UserStatus {
    type Error = DatabaseError;

    fn try_from(value: &str) -> std::result::Result<Self, Self::Error> {
        match value {
            "active" => Ok(Self::Active),
            "disabled" => Ok(Self::Disabled),
            "locked" => Ok(Self::Locked),
            _ => Err(DatabaseError::InvalidState(format!(
                "unknown user status: {value}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SessionDurations {
    pub idle_ms: i64,
    pub absolute_ms: i64,
}

#[derive(Debug, Clone)]
pub struct NewSession {
    pub session_id: String,
    pub token_hash: Vec<u8>,
    pub csrf_secret_hash: Vec<u8>,
    pub source_ip: Option<String>,
    pub user_agent: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SessionIdentity {
    pub session_id: String,
    pub user_id: String,
    pub username: String,
    pub display_name: String,
    pub email: Option<String>,
    pub must_change_password: bool,
    pub roles: Vec<String>,
    pub permissions: Vec<Permission>,
    pub row_version: i64,
    pub idle_expires_at_ms: i64,
    pub absolute_expires_at_ms: i64,
}

impl SessionIdentity {
    pub fn has_permission(&self, permission: Permission) -> bool {
        self.permissions.binary_search(&permission).is_ok()
    }

    pub fn require_permission(&self, permission: Permission) -> Result<()> {
        if self.has_permission(permission) {
            Ok(())
        } else {
            Err(DatabaseError::PermissionDenied(permission.as_str().into()))
        }
    }
}

#[derive(Debug, Clone)]
pub struct AuthenticatedSession {
    pub identity: SessionIdentity,
    pub csrf_secret_hash: Vec<u8>,
}

impl Database {
    pub async fn setup_required(&self) -> Result<bool> {
        let count = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM users")
            .fetch_one(&self.pool)
            .await?;
        Ok(count == 0)
    }

    pub async fn create_first_admin(
        &self,
        input: CreateFirstAdmin,
        current_time_ms: i64,
    ) -> Result<FirstAdmin> {
        let mut connection = self.pool.acquire().await?;
        begin_immediate(&mut connection).await?;
        let result = self
            .create_first_admin_in_transaction(&mut connection, input, current_time_ms)
            .await;
        finish_transaction(&mut connection, result).await
    }

    async fn create_first_admin_in_transaction(
        &self,
        connection: &mut SqliteConnection,
        input: CreateFirstAdmin,
        current_time_ms: i64,
    ) -> Result<FirstAdmin> {
        let user_count = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM users")
            .fetch_one(&mut *connection)
            .await?;
        if user_count != 0 {
            return Err(DatabaseError::SetupComplete);
        }
        let admin_role_exists =
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM roles WHERE id = ?")
                .bind(ADMIN_ROLE_ID)
                .fetch_one(&mut *connection)
                .await?;
        if admin_role_exists != 1 {
            return Err(DatabaseError::InvalidState(
                "system Admin role is unavailable".into(),
            ));
        }

        let user_id = Uuid::now_v7().to_string();
        sqlx::query(
            r#"
            INSERT INTO users (
                id, username, username_normalized, display_name, email, email_normalized,
                password_hash, status, failed_login_count, password_changed_at_ms,
                created_at_ms, updated_at_ms, must_change_password
            ) VALUES (?, ?, ?, ?, ?, ?, ?, 'active', 0, ?, ?, ?, 0)
            "#,
        )
        .bind(&user_id)
        .bind(&input.username)
        .bind(&input.username_normalized)
        .bind(&input.display_name)
        .bind(&input.email)
        .bind(&input.email_normalized)
        .bind(&input.password_hash)
        .bind(current_time_ms)
        .bind(current_time_ms)
        .bind(current_time_ms)
        .execute(&mut *connection)
        .await?;
        sqlx::query(
            r#"
            INSERT INTO user_roles (user_id, role_id, granted_at_ms, granted_by_user_id)
            VALUES (?, ?, ?, ?)
            "#,
        )
        .bind(&user_id)
        .bind(ADMIN_ROLE_ID)
        .bind(current_time_ms)
        .bind(&user_id)
        .execute(&mut *connection)
        .await?;
        append_audit_event_in_transaction(
            connection,
            AuditEventInput::user(
                current_time_ms,
                &user_id,
                "setup.admin.create",
                "user",
                &user_id,
                json!({"username": input.username_normalized}),
            ),
        )
        .await?;

        Ok(FirstAdmin {
            id: user_id,
            username: input.username,
            display_name: input.display_name,
            email: input.email,
            row_version: 1,
        })
    }

    pub async fn login_user(&self, username_normalized: &str) -> Result<Option<LoginUser>> {
        let row = sqlx::query_as::<_, LoginUserRow>(
            r#"
            SELECT
                id, username, display_name, email, password_hash, status,
                failed_login_count, locked_until_ms, must_change_password, row_version
            FROM users
            WHERE username_normalized = ? AND deleted_at_ms IS NULL
            "#,
        )
        .bind(username_normalized)
        .fetch_optional(&self.pool)
        .await?;
        row.map(LoginUser::try_from).transpose()
    }

    pub async fn record_login_failure(
        &self,
        user_id: &str,
        current_time_ms: i64,
        failure_limit: i64,
        lockout_ms: i64,
    ) -> Result<bool> {
        if failure_limit <= 0 || lockout_ms <= 0 {
            return Err(DatabaseError::InvalidState(
                "login lockout configuration must be positive".into(),
            ));
        }
        let mut connection = self.pool.acquire().await?;
        begin_immediate(&mut connection).await?;
        let result = async {
            let failed_login_count = sqlx::query_scalar::<_, i64>(
                "SELECT failed_login_count FROM users WHERE id = ? AND deleted_at_ms IS NULL",
            )
            .bind(user_id)
            .fetch_optional(&mut *connection)
            .await?
            .ok_or(DatabaseError::NotFound)?;
            let failed_login_count = failed_login_count.saturating_add(1);
            let locked = failed_login_count >= failure_limit;
            let locked_until_ms = locked.then(|| current_time_ms.saturating_add(lockout_ms));
            sqlx::query(
                r#"
                UPDATE users
                SET failed_login_count = ?,
                    status = CASE WHEN ? THEN 'locked' ELSE status END,
                    locked_until_ms = ?,
                    updated_at_ms = ?,
                    row_version = row_version + 1
                WHERE id = ?
                "#,
            )
            .bind(failed_login_count)
            .bind(locked)
            .bind(locked_until_ms)
            .bind(current_time_ms)
            .bind(user_id)
            .execute(&mut *connection)
            .await?;
            if locked {
                revoke_sessions_in_transaction(
                    &mut connection,
                    user_id,
                    current_time_ms,
                    "account_locked",
                )
                .await?;
            }
            append_audit_event_in_transaction(
                &mut connection,
                AuditEventInput {
                    occurred_at_ms: current_time_ms,
                    actor_type: AuditActorType::User,
                    actor_id: Some(user_id.to_owned()),
                    action: "auth.login".into(),
                    target_type: "session".into(),
                    target_id: None,
                    result: AuditResult::Failure,
                    source_ip: None,
                    user_agent: None,
                    request_id: None,
                    metadata: json!({"reason": "invalid_credentials", "locked": locked}),
                },
            )
            .await?;
            Ok(locked)
        }
        .await;
        finish_transaction(&mut connection, result).await
    }

    pub async fn create_session(
        &self,
        user_id: &str,
        session: NewSession,
        durations: SessionDurations,
        current_time_ms: i64,
    ) -> Result<AuthenticatedSession> {
        validate_session_durations(durations)?;
        let mut connection = self.pool.acquire().await?;
        begin_immediate(&mut connection).await?;
        let result = async {
            let status = sqlx::query_as::<_, UserSessionStatusRow>(
                r#"
                SELECT status, locked_until_ms
                FROM users
                WHERE id = ? AND deleted_at_ms IS NULL
                "#,
            )
            .bind(user_id)
            .fetch_optional(&mut *connection)
            .await?
            .ok_or(DatabaseError::NotFound)?;
            if status.status == "disabled"
                || (status.status == "locked"
                    && status
                        .locked_until_ms
                        .is_none_or(|until| until > current_time_ms))
            {
                return Err(DatabaseError::AccountLocked);
            }

            let session_id = session.session_id;
            let absolute_expires_at_ms = current_time_ms.saturating_add(durations.absolute_ms);
            let idle_expires_at_ms = current_time_ms
                .saturating_add(durations.idle_ms)
                .min(absolute_expires_at_ms);
            sqlx::query(
                r#"
                INSERT INTO sessions (
                    id, user_id, token_hash, csrf_secret_hash, source_ip, user_agent,
                    created_at_ms, last_seen_at_ms, idle_expires_at_ms, absolute_expires_at_ms
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                "#,
            )
            .bind(&session_id)
            .bind(user_id)
            .bind(session.token_hash)
            .bind(session.csrf_secret_hash)
            .bind(&session.source_ip)
            .bind(&session.user_agent)
            .bind(current_time_ms)
            .bind(current_time_ms)
            .bind(idle_expires_at_ms)
            .bind(absolute_expires_at_ms)
            .execute(&mut *connection)
            .await?;
            sqlx::query(
                r#"
                UPDATE users
                SET status = 'active',
                    failed_login_count = 0,
                    locked_until_ms = NULL,
                    last_login_at_ms = ?,
                    updated_at_ms = ?,
                    row_version = row_version + 1
                WHERE id = ?
                "#,
            )
            .bind(current_time_ms)
            .bind(current_time_ms)
            .bind(user_id)
            .execute(&mut *connection)
            .await?;
            append_audit_event_in_transaction(
                &mut connection,
                AuditEventInput {
                    occurred_at_ms: current_time_ms,
                    actor_type: AuditActorType::User,
                    actor_id: Some(user_id.to_owned()),
                    action: "auth.login".into(),
                    target_type: "session".into(),
                    target_id: Some(session_id.clone()),
                    result: AuditResult::Success,
                    source_ip: session.source_ip,
                    user_agent: session.user_agent,
                    request_id: None,
                    metadata: json!({}),
                },
            )
            .await?;
            load_authenticated_session(&mut connection, &session_id).await
        }
        .await;
        finish_transaction(&mut connection, result).await
    }

    pub async fn authenticate_session(
        &self,
        token_hash: &[u8],
        idle_extension_ms: i64,
        current_time_ms: i64,
    ) -> Result<Option<AuthenticatedSession>> {
        if idle_extension_ms <= 0 {
            return Err(DatabaseError::InvalidState(
                "session idle extension must be positive".into(),
            ));
        }
        let mut connection = self.pool.acquire().await?;
        begin_immediate(&mut connection).await?;
        let result = async {
            let row = sqlx::query_as::<_, SessionLookupRow>(
                r#"
                SELECT
                    session.id, session.revoked_at_ms, session.idle_expires_at_ms,
                    session.absolute_expires_at_ms, user.status, user.locked_until_ms,
                    user.deleted_at_ms
                FROM sessions AS session
                JOIN users AS user ON user.id = session.user_id
                WHERE session.token_hash = ?
                "#,
            )
            .bind(token_hash)
            .fetch_optional(&mut *connection)
            .await?;
            let Some(row) = row else {
                return Ok(None);
            };
            if row.revoked_at_ms.is_some()
                || row.status == "disabled"
                || (row.status == "locked"
                    && row
                        .locked_until_ms
                        .is_none_or(|until| until > current_time_ms))
                || row.deleted_at_ms.is_some()
            {
                return Ok(None);
            }
            if row.idle_expires_at_ms <= current_time_ms
                || row.absolute_expires_at_ms <= current_time_ms
            {
                sqlx::query(
                    r#"
                    UPDATE sessions
                    SET revoked_at_ms = COALESCE(revoked_at_ms, ?),
                        revoke_reason = COALESCE(revoke_reason, 'expired')
                    WHERE id = ?
                    "#,
                )
                .bind(current_time_ms)
                .bind(&row.id)
                .execute(&mut *connection)
                .await?;
                return Ok(None);
            }
            let idle_expires_at_ms = current_time_ms
                .saturating_add(idle_extension_ms)
                .min(row.absolute_expires_at_ms);
            sqlx::query(
                r#"
                UPDATE sessions
                SET last_seen_at_ms = ?, idle_expires_at_ms = ?
                WHERE id = ?
                "#,
            )
            .bind(current_time_ms)
            .bind(idle_expires_at_ms)
            .bind(&row.id)
            .execute(&mut *connection)
            .await?;
            load_authenticated_session(&mut connection, &row.id)
                .await
                .map(Some)
        }
        .await;
        finish_transaction(&mut connection, result).await
    }

    pub async fn revoke_session(
        &self,
        session_id: &str,
        actor_user_id: &str,
        current_time_ms: i64,
        reason: &str,
    ) -> Result<()> {
        let mut connection = self.pool.acquire().await?;
        begin_immediate(&mut connection).await?;
        let result = async {
            let revoked = sqlx::query(
                r#"
                UPDATE sessions
                SET revoked_at_ms = COALESCE(revoked_at_ms, ?),
                    revoke_reason = COALESCE(revoke_reason, ?)
                WHERE id = ? AND user_id = ?
                "#,
            )
            .bind(current_time_ms)
            .bind(reason)
            .bind(session_id)
            .bind(actor_user_id)
            .execute(&mut *connection)
            .await?;
            if revoked.rows_affected() != 1 {
                return Err(DatabaseError::NotFound);
            }
            append_audit_event_in_transaction(
                &mut connection,
                AuditEventInput::user(
                    current_time_ms,
                    actor_user_id,
                    "auth.logout",
                    "session",
                    session_id,
                    json!({"reason": reason}),
                ),
            )
            .await
        }
        .await;
        finish_transaction(&mut connection, result).await
    }

    pub async fn revoke_all_user_sessions(
        &self,
        user_id: &str,
        current_time_ms: i64,
        reason: &str,
    ) -> Result<u64> {
        let revoked = sqlx::query(
            r#"
            UPDATE sessions
            SET revoked_at_ms = ?, revoke_reason = ?
            WHERE user_id = ? AND revoked_at_ms IS NULL
            "#,
        )
        .bind(current_time_ms)
        .bind(reason)
        .bind(user_id)
        .execute(&self.pool)
        .await?;
        Ok(revoked.rows_affected())
    }

    pub async fn set_user_status_safely(
        &self,
        user_id: &str,
        status: UserStatus,
        actor_user_id: &str,
        current_time_ms: i64,
    ) -> Result<()> {
        let mut connection = self.pool.acquire().await?;
        begin_immediate(&mut connection).await?;
        let result = async {
            if status == UserStatus::Disabled
                && user_is_effective_admin(&mut connection, user_id, current_time_ms).await?
                && count_effective_admins(&mut connection, current_time_ms).await? <= 1
            {
                return Err(DatabaseError::LastAdmin);
            }
            let updated = sqlx::query(
                r#"
                UPDATE users
                SET status = ?, updated_at_ms = ?, row_version = row_version + 1
                WHERE id = ? AND deleted_at_ms IS NULL
                "#,
            )
            .bind(status.as_str())
            .bind(current_time_ms)
            .bind(user_id)
            .execute(&mut *connection)
            .await?;
            if updated.rows_affected() != 1 {
                return Err(DatabaseError::NotFound);
            }
            if status == UserStatus::Disabled {
                revoke_sessions_in_transaction(
                    &mut connection,
                    user_id,
                    current_time_ms,
                    "user_disabled",
                )
                .await?;
            }
            append_audit_event_in_transaction(
                &mut connection,
                AuditEventInput::user(
                    current_time_ms,
                    actor_user_id,
                    "user.status.update",
                    "user",
                    user_id,
                    json!({"status": status.as_str()}),
                ),
            )
            .await
        }
        .await;
        finish_transaction(&mut connection, result).await
    }

    pub async fn replace_user_roles_safely(
        &self,
        user_id: &str,
        role_ids: &[String],
        actor_user_id: &str,
        current_time_ms: i64,
    ) -> Result<()> {
        let mut connection = self.pool.acquire().await?;
        begin_immediate(&mut connection).await?;
        let result = async {
            let existing = sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM users WHERE id = ? AND deleted_at_ms IS NULL",
            )
            .bind(user_id)
            .fetch_one(&mut *connection)
            .await?;
            if existing != 1 {
                return Err(DatabaseError::NotFound);
            }
            let had_admin =
                user_is_effective_admin(&mut connection, user_id, current_time_ms).await?;
            let keeps_admin = role_ids.iter().any(|role_id| role_id == ADMIN_ROLE_ID);
            if had_admin
                && !keeps_admin
                && count_effective_admins(&mut connection, current_time_ms).await? <= 1
            {
                return Err(DatabaseError::LastAdmin);
            }
            let mut unique_role_ids = role_ids.to_vec();
            unique_role_ids.sort();
            unique_role_ids.dedup();
            if unique_role_ids.is_empty() {
                return Err(DatabaseError::InvalidState(
                    "a user must retain at least one role".into(),
                ));
            }
            let role_count_query = format!(
                "SELECT COUNT(*) FROM roles WHERE id IN ({})",
                vec!["?"; unique_role_ids.len()].join(",")
            );
            let role_count = sqlx::query_scalar::<_, i64>(&role_count_query);
            let mut role_count = role_count;
            for role_id in &unique_role_ids {
                role_count = role_count.bind(role_id);
            }
            if role_count.fetch_one(&mut *connection).await?
                != i64::try_from(unique_role_ids.len())
                    .map_err(|_| DatabaseError::InvalidState("too many roles".into()))?
            {
                return Err(DatabaseError::NotFound);
            }
            sqlx::query("DELETE FROM user_roles WHERE user_id = ?")
                .bind(user_id)
                .execute(&mut *connection)
                .await?;
            for role_id in &unique_role_ids {
                sqlx::query(
                    r#"
                    INSERT INTO user_roles (
                        user_id, role_id, granted_at_ms, granted_by_user_id
                    ) VALUES (?, ?, ?, ?)
                    "#,
                )
                .bind(user_id)
                .bind(role_id)
                .bind(current_time_ms)
                .bind(actor_user_id)
                .execute(&mut *connection)
                .await?;
            }
            revoke_sessions_in_transaction(
                &mut connection,
                user_id,
                current_time_ms,
                "roles_changed",
            )
            .await?;
            append_audit_event_in_transaction(
                &mut connection,
                AuditEventInput::user(
                    current_time_ms,
                    actor_user_id,
                    "user.roles.update",
                    "user",
                    user_id,
                    json!({"role_ids": unique_role_ids}),
                ),
            )
            .await
        }
        .await;
        finish_transaction(&mut connection, result).await
    }
}

fn validate_session_durations(durations: SessionDurations) -> Result<()> {
    if durations.idle_ms <= 0
        || durations.absolute_ms <= 0
        || durations.idle_ms > durations.absolute_ms
    {
        return Err(DatabaseError::InvalidState(
            "invalid session expiry configuration".into(),
        ));
    }
    Ok(())
}

async fn load_authenticated_session(
    connection: &mut SqliteConnection,
    session_id: &str,
) -> Result<AuthenticatedSession> {
    let row = sqlx::query_as::<_, AuthenticatedSessionRow>(
        r#"
        SELECT
            session.id AS session_id, session.user_id, session.csrf_secret_hash,
            session.idle_expires_at_ms, session.absolute_expires_at_ms,
            user.username, user.display_name, user.email, user.must_change_password,
            user.row_version
        FROM sessions AS session
        JOIN users AS user ON user.id = session.user_id
        WHERE session.id = ?
        "#,
    )
    .bind(session_id)
    .fetch_one(&mut *connection)
    .await?;
    let roles = sqlx::query_scalar::<_, String>(
        r#"
        SELECT role.name
        FROM user_roles
        JOIN roles AS role ON role.id = user_roles.role_id
        WHERE user_roles.user_id = ?
        ORDER BY role.name_normalized
        "#,
    )
    .bind(&row.user_id)
    .fetch_all(&mut *connection)
    .await?;
    let permission_keys = sqlx::query_scalar::<_, String>(
        r#"
        SELECT DISTINCT permission.permission_key
        FROM user_roles
        JOIN role_permissions USING (role_id)
        JOIN permissions AS permission ON permission.id = role_permissions.permission_id
        WHERE user_roles.user_id = ?
        ORDER BY permission.permission_key
        "#,
    )
    .bind(&row.user_id)
    .fetch_all(&mut *connection)
    .await?;
    let mut permissions = permission_keys
        .into_iter()
        .map(|key| Permission::try_from(key.as_str()).map_err(DatabaseError::InvalidState))
        .collect::<Result<Vec<_>>>()?;
    permissions.sort();
    Ok(AuthenticatedSession {
        identity: SessionIdentity {
            session_id: row.session_id,
            user_id: row.user_id,
            username: row.username,
            display_name: row.display_name,
            email: row.email,
            must_change_password: row.must_change_password != 0,
            roles,
            permissions,
            row_version: row.row_version,
            idle_expires_at_ms: row.idle_expires_at_ms,
            absolute_expires_at_ms: row.absolute_expires_at_ms,
        },
        csrf_secret_hash: row.csrf_secret_hash,
    })
}

async fn user_is_effective_admin(
    connection: &mut SqliteConnection,
    user_id: &str,
    current_time_ms: i64,
) -> Result<bool> {
    let count = sqlx::query_scalar::<_, i64>(
        r#"
        SELECT COUNT(*)
        FROM users AS user
        JOIN user_roles ON user_roles.user_id = user.id
        WHERE user.id = ?
          AND user_roles.role_id = ?
          AND user.deleted_at_ms IS NULL
          AND (
              user.status = 'active'
              OR (
                  user.status = 'locked'
                  AND user.locked_until_ms IS NOT NULL
                  AND user.locked_until_ms <= ?
              )
          )
        "#,
    )
    .bind(user_id)
    .bind(ADMIN_ROLE_ID)
    .bind(current_time_ms)
    .fetch_one(connection)
    .await?;
    Ok(count > 0)
}

async fn count_effective_admins(
    connection: &mut SqliteConnection,
    current_time_ms: i64,
) -> Result<i64> {
    sqlx::query_scalar::<_, i64>(
        r#"
        SELECT COUNT(DISTINCT user.id)
        FROM users AS user
        JOIN user_roles ON user_roles.user_id = user.id
        WHERE user_roles.role_id = ?
          AND user.deleted_at_ms IS NULL
          AND (
              user.status = 'active'
              OR (
                  user.status = 'locked'
                  AND user.locked_until_ms IS NOT NULL
                  AND user.locked_until_ms <= ?
              )
          )
        "#,
    )
    .bind(ADMIN_ROLE_ID)
    .bind(current_time_ms)
    .fetch_one(connection)
    .await
    .map_err(DatabaseError::Sqlx)
}

async fn revoke_sessions_in_transaction(
    connection: &mut SqliteConnection,
    user_id: &str,
    current_time_ms: i64,
    reason: &str,
) -> Result<()> {
    sqlx::query(
        r#"
        UPDATE sessions
        SET revoked_at_ms = ?, revoke_reason = ?
        WHERE user_id = ? AND revoked_at_ms IS NULL
        "#,
    )
    .bind(current_time_ms)
    .bind(reason)
    .bind(user_id)
    .execute(connection)
    .await?;
    Ok(())
}

impl TryFrom<LoginUserRow> for LoginUser {
    type Error = DatabaseError;

    fn try_from(row: LoginUserRow) -> Result<Self> {
        Ok(Self {
            id: row.id,
            username: row.username,
            display_name: row.display_name,
            email: row.email,
            password_hash: row.password_hash,
            status: UserStatus::try_from(row.status.as_str())?,
            failed_login_count: row.failed_login_count,
            locked_until_ms: row.locked_until_ms,
            must_change_password: row.must_change_password != 0,
            row_version: row.row_version,
        })
    }
}

#[derive(Debug, FromRow)]
struct LoginUserRow {
    id: String,
    username: String,
    display_name: String,
    email: Option<String>,
    password_hash: String,
    status: String,
    failed_login_count: i64,
    locked_until_ms: Option<i64>,
    must_change_password: i64,
    row_version: i64,
}

#[derive(Debug, FromRow)]
struct UserSessionStatusRow {
    status: String,
    locked_until_ms: Option<i64>,
}

#[derive(Debug, FromRow)]
struct SessionLookupRow {
    id: String,
    revoked_at_ms: Option<i64>,
    idle_expires_at_ms: i64,
    absolute_expires_at_ms: i64,
    status: String,
    locked_until_ms: Option<i64>,
    deleted_at_ms: Option<i64>,
}

#[derive(Debug, FromRow)]
struct AuthenticatedSessionRow {
    session_id: String,
    user_id: String,
    csrf_secret_hash: Vec<u8>,
    idle_expires_at_ms: i64,
    absolute_expires_at_ms: i64,
    username: String,
    display_name: String,
    email: Option<String>,
    must_change_password: i64,
    row_version: i64,
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use panel_core::security::{PasswordEngine, csrf_hash, sha256};

    use super::*;

    async fn database() -> Database {
        let database = Database::connect("sqlite::memory:").await.unwrap();
        database.migrate().await.unwrap();
        database
    }

    async fn file_database(test_name: &str) -> (Database, PathBuf) {
        let path = std::env::temp_dir().join(format!("panel-{test_name}-{}.db", Uuid::now_v7()));
        let database = Database::connect(&format!("sqlite://{}", path.display()))
            .await
            .unwrap();
        database.migrate().await.unwrap();
        (database, path)
    }

    async fn remove_database(database: Database, path: PathBuf) {
        database.pool.close().await;
        let _ = fs::remove_file(path);
    }

    fn admin_input(username: &str) -> CreateFirstAdmin {
        let password = PasswordEngine::new(8, 1, 1)
            .hash_password("a sufficiently long password")
            .unwrap();
        CreateFirstAdmin {
            username: username.into(),
            username_normalized: username.into(),
            display_name: "Administrator".into(),
            email: None,
            email_normalized: None,
            password_hash: password,
        }
    }

    async fn first_admin(database: &Database) -> FirstAdmin {
        database
            .create_first_admin(admin_input("admin"), 100)
            .await
            .unwrap()
    }

    async fn session(database: &Database, user_id: &str, now: i64) -> AuthenticatedSession {
        let session_id_for_csrf = "csrf-binding";
        database
            .create_session(
                user_id,
                NewSession {
                    session_id: Uuid::now_v7().to_string(),
                    token_hash: sha256(b"session-token"),
                    csrf_secret_hash: csrf_hash(session_id_for_csrf, "csrf-token"),
                    source_ip: None,
                    user_agent: None,
                },
                SessionDurations {
                    idle_ms: 100,
                    absolute_ms: 1000,
                },
                now,
            )
            .await
            .unwrap()
    }

    async fn insert_user_with_role(
        database: &Database,
        user_id: &str,
        username: &str,
        role_id: &str,
    ) {
        sqlx::query(
            r#"
            INSERT INTO users (
                id, username, username_normalized, display_name, password_hash,
                password_changed_at_ms, created_at_ms, updated_at_ms
            ) VALUES (?, ?, ?, ?, 'test-hash', 1, 1, 1)
            "#,
        )
        .bind(user_id)
        .bind(username)
        .bind(username)
        .bind(username)
        .execute(database.pool())
        .await
        .unwrap();
        sqlx::query("INSERT INTO user_roles (user_id, role_id, granted_at_ms) VALUES (?, ?, 1)")
            .bind(user_id)
            .bind(role_id)
            .execute(database.pool())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn first_admin_setup_is_single_use() {
        let database = database().await;
        assert!(database.setup_required().await.unwrap());

        first_admin(&database).await;

        assert!(!database.setup_required().await.unwrap());
        assert!(matches!(
            database
                .create_first_admin(admin_input("second"), 200)
                .await,
            Err(DatabaseError::SetupComplete)
        ));
    }

    #[tokio::test]
    async fn concurrent_first_admin_setup_creates_exactly_one_user() {
        let (database, path) = file_database("setup-race").await;
        let first_database = database.clone();
        let second_database = database.clone();
        let (first, second) = tokio::join!(
            first_database.create_first_admin(admin_input("first"), 100),
            second_database.create_first_admin(admin_input("second"), 100),
        );
        let outcomes = [first, second];

        assert_eq!(outcomes.iter().filter(|outcome| outcome.is_ok()).count(), 1);
        assert_eq!(
            outcomes
                .iter()
                .filter(|outcome| matches!(outcome, Err(DatabaseError::SetupComplete)))
                .count(),
            1
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM users")
                .fetch_one(database.pool())
                .await
                .unwrap(),
            1
        );
        remove_database(database, path).await;
    }

    #[tokio::test]
    async fn sessions_expire_and_revocation_is_enforced() {
        let database = database().await;
        let admin = first_admin(&database).await;
        let authenticated = session(&database, &admin.id, 100).await;

        assert!(
            database
                .authenticate_session(&sha256(b"session-token"), 100, 150)
                .await
                .unwrap()
                .is_some()
        );
        database
            .revoke_session(&authenticated.identity.session_id, &admin.id, 160, "logout")
            .await
            .unwrap();
        assert!(
            database
                .authenticate_session(&sha256(b"session-token"), 100, 170)
                .await
                .unwrap()
                .is_none()
        );

        let second_hash = sha256(b"second-token");
        database
            .create_session(
                &admin.id,
                NewSession {
                    session_id: Uuid::now_v7().to_string(),
                    token_hash: second_hash.clone(),
                    csrf_secret_hash: vec![0; 32],
                    source_ip: None,
                    user_agent: None,
                },
                SessionDurations {
                    idle_ms: 10,
                    absolute_ms: 20,
                },
                200,
            )
            .await
            .unwrap();
        assert!(
            database
                .authenticate_session(&second_hash, 10, 221)
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn admin_role_extracts_all_permissions_and_enforces_them() {
        let database = database().await;
        let admin = first_admin(&database).await;
        let identity = session(&database, &admin.id, 100).await.identity;

        assert_eq!(identity.permissions.len(), Permission::ALL.len());
        assert!(identity.has_permission(Permission::UsersManage));
        assert!(
            identity
                .require_permission(Permission::SecretsWrite)
                .is_ok()
        );
    }

    #[tokio::test]
    async fn viewer_permissions_are_extracted_and_management_is_denied() {
        let database = database().await;
        let viewer_id = "018f1000-0000-7000-8000-000000000099";
        insert_user_with_role(
            &database,
            viewer_id,
            "viewer",
            "018f2000-0000-7000-8000-000000000104",
        )
        .await;
        let identity = session(&database, viewer_id, 100).await.identity;

        assert!(identity.has_permission(Permission::ScriptsRead));
        assert!(!identity.has_permission(Permission::UsersManage));
        assert!(matches!(
            identity.require_permission(Permission::UsersManage),
            Err(DatabaseError::PermissionDenied(_))
        ));
    }

    #[tokio::test]
    async fn last_admin_cannot_be_disabled_or_stripped_of_admin_role() {
        let database = database().await;
        let admin = first_admin(&database).await;

        assert!(matches!(
            database
                .set_user_status_safely(&admin.id, UserStatus::Disabled, &admin.id, 200)
                .await,
            Err(DatabaseError::LastAdmin)
        ));
        assert!(matches!(
            database
                .replace_user_roles_safely(
                    &admin.id,
                    &["018f2000-0000-7000-8000-000000000104".into()],
                    &admin.id,
                    200,
                )
                .await,
            Err(DatabaseError::LastAdmin)
        ));

        let second_admin_id = "018f1000-0000-7000-8000-000000000098";
        insert_user_with_role(&database, second_admin_id, "second-admin", ADMIN_ROLE_ID).await;
        database
            .set_user_status_safely(second_admin_id, UserStatus::Locked, &admin.id, 250)
            .await
            .unwrap();
        assert!(matches!(
            database
                .set_user_status_safely(&admin.id, UserStatus::Disabled, second_admin_id, 260,)
                .await,
            Err(DatabaseError::LastAdmin)
        ));
        database
            .set_user_status_safely(second_admin_id, UserStatus::Active, &admin.id, 270)
            .await
            .unwrap();
        database
            .set_user_status_safely(&admin.id, UserStatus::Disabled, second_admin_id, 300)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn concurrent_admin_disables_leave_one_effective_admin() {
        let (database, path) = file_database("last-admin-race").await;
        let first = first_admin(&database).await;
        let second_id = "018f1000-0000-7000-8000-000000000097";
        insert_user_with_role(&database, second_id, "second-admin", ADMIN_ROLE_ID).await;
        let first_database = database.clone();
        let second_database = database.clone();
        let (disable_first, disable_second) = tokio::join!(
            first_database.set_user_status_safely(&first.id, UserStatus::Disabled, second_id, 300),
            second_database.set_user_status_safely(second_id, UserStatus::Disabled, &first.id, 300),
        );
        let outcomes = [disable_first, disable_second];

        assert_eq!(outcomes.iter().filter(|outcome| outcome.is_ok()).count(), 1);
        assert_eq!(
            outcomes
                .iter()
                .filter(|outcome| matches!(outcome, Err(DatabaseError::LastAdmin)))
                .count(),
            1
        );
        let mut connection = database.pool.acquire().await.unwrap();
        assert_eq!(
            count_effective_admins(&mut connection, 300).await.unwrap(),
            1
        );
        drop(connection);
        remove_database(database, path).await;
    }
}
