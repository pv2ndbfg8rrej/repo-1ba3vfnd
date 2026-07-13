use std::sync::Arc;

use axum::{
    Json,
    http::{
        HeaderMap, HeaderValue, StatusCode,
        header::{COOKIE, SET_COOKIE, USER_AGENT},
    },
    response::{IntoResponse, Response},
};
use panel_core::{
    Permission, now_ms,
    security::{
        PasswordEngine, constant_time_eq, csrf_hash, generate_token, normalize_email,
        normalize_username, sha256,
    },
};
use panel_db::{
    AuthenticatedSession, CreateFirstAdmin, DatabaseError, FirstAdmin, NewSession, SessionIdentity,
    UserStatus,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{AppError, AppState};

const SESSION_COOKIE: &str = "panel_session";
const CSRF_COOKIE: &str = "panel_csrf";
const SETUP_TOKEN_HEADER: &str = "x-setup-token";
const CSRF_HEADER: &str = "x-csrf-token";
const LOGIN_FAILURE_LIMIT: i64 = 5;
const LOGIN_LOCKOUT_MS: i64 = 15 * 60 * 1000;

#[derive(Debug, Serialize)]
pub(crate) struct SetupStatus {
    setup_required: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetupAdminRequest {
    username: String,
    display_name: String,
    email: Option<String>,
    password: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LoginRequest {
    username: String,
    password: String,
}

#[derive(Debug, Serialize)]
struct LoginResponse {
    user: CurrentUserResponse,
    csrf_token: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct CurrentUserResponse {
    id: String,
    username: String,
    display_name: String,
    email: Option<String>,
    must_change_password: bool,
    roles: Vec<String>,
    permissions: Vec<&'static str>,
    row_version: i64,
}

impl From<SessionIdentity> for CurrentUserResponse {
    fn from(identity: SessionIdentity) -> Self {
        Self {
            id: identity.user_id,
            username: identity.username,
            display_name: identity.display_name,
            email: identity.email,
            must_change_password: identity.must_change_password,
            roles: identity.roles,
            permissions: identity
                .permissions
                .into_iter()
                .map(Permission::as_str)
                .collect(),
            row_version: identity.row_version,
        }
    }
}

pub(crate) async fn setup_status(
    axum::extract::State(state): axum::extract::State<AppState>,
) -> Result<Json<SetupStatus>, AppError> {
    Ok(Json(SetupStatus {
        setup_required: state.database.setup_required().await?,
    }))
}

pub(crate) async fn setup_admin(
    axum::extract::State(state): axum::extract::State<AppState>,
    headers: HeaderMap,
    Json(request): Json<SetupAdminRequest>,
) -> Result<(StatusCode, Json<FirstAdmin>), AppError> {
    if !state.database.setup_required().await? {
        return Err(AppError::SetupComplete);
    }
    let setup_token = state
        .setup_token
        .as_deref()
        .ok_or(AppError::SetupTokenUnavailable)?;
    let supplied = headers
        .get(SETUP_TOKEN_HEADER)
        .map(HeaderValue::as_bytes)
        .ok_or(AppError::Unauthorized)?;
    if !constant_time_eq(setup_token, supplied) {
        return Err(AppError::Unauthorized);
    }

    validate_username(&request.username)?;
    validate_display_name(&request.display_name)?;
    validate_password(&request.password)?;
    let username_normalized = normalize_username(&request.username);
    let email = request
        .email
        .map(|email| email.trim().to_owned())
        .filter(|email| !email.is_empty());
    let email_normalized = email.as_deref().map(normalize_email);
    let password_hash = state.password_engine.hash_password(&request.password)?;
    let admin = state
        .database
        .create_first_admin(
            CreateFirstAdmin {
                username: request.username.trim().to_owned(),
                username_normalized,
                display_name: request.display_name.trim().to_owned(),
                email,
                email_normalized,
                password_hash,
            },
            now_ms(),
        )
        .await?;
    Ok((StatusCode::CREATED, Json(admin)))
}

pub(crate) async fn login(
    axum::extract::State(state): axum::extract::State<AppState>,
    headers: HeaderMap,
    Json(request): Json<LoginRequest>,
) -> Result<Response, AppError> {
    validate_login(&request)?;
    let username_normalized = normalize_username(&request.username);
    let Some(user) = state.database.login_user(&username_normalized).await? else {
        state
            .password_engine
            .verify_password(&request.password, &state.dummy_password_hash)?;
        return Err(AppError::Unauthorized);
    };
    if user.status == UserStatus::Disabled {
        state
            .password_engine
            .verify_password(&request.password, &state.dummy_password_hash)?;
        return Err(AppError::Unauthorized);
    }
    let current_time_ms = now_ms();
    if user.status == UserStatus::Locked
        && user
            .locked_until_ms
            .is_none_or(|locked_until_ms| locked_until_ms > current_time_ms)
    {
        return Err(AppError::AccountLocked);
    }
    if !state
        .password_engine
        .verify_password(&request.password, &user.password_hash)?
    {
        let locked = state
            .database
            .record_login_failure(
                &user.id,
                current_time_ms,
                LOGIN_FAILURE_LIMIT,
                LOGIN_LOCKOUT_MS,
            )
            .await?;
        return Err(if locked {
            AppError::AccountLocked
        } else {
            AppError::Unauthorized
        });
    }

    let session_id = Uuid::now_v7().to_string();
    let session_token = generate_token()?;
    let csrf_token = generate_token()?;
    let authenticated = state
        .database
        .create_session(
            &user.id,
            NewSession {
                session_id: session_id.clone(),
                token_hash: sha256(session_token.as_bytes()),
                csrf_secret_hash: csrf_hash(&session_id, &csrf_token),
                source_ip: None,
                user_agent: header_string(&headers, USER_AGENT),
            },
            state.session_durations,
            current_time_ms,
        )
        .await?;
    let absolute_seconds = (state.session_durations.absolute_ms.saturating_add(999) / 1000).max(1);
    let mut response = Json(LoginResponse {
        user: authenticated.identity.into(),
        csrf_token: csrf_token.clone(),
    })
    .into_response();
    append_set_cookie(
        response.headers_mut(),
        session_cookie(&session_token, absolute_seconds, state.cookie_secure),
    )?;
    append_set_cookie(
        response.headers_mut(),
        csrf_cookie(&csrf_token, absolute_seconds, state.cookie_secure),
    )?;
    Ok(response)
}

pub(crate) async fn current_user(
    axum::extract::State(state): axum::extract::State<AppState>,
    headers: HeaderMap,
) -> Result<Json<CurrentUserResponse>, AppError> {
    let authenticated = AuthenticatedRequest::extract(&state, &headers).await?;
    Ok(Json(authenticated.session.identity.into()))
}

pub(crate) async fn logout(
    axum::extract::State(state): axum::extract::State<AppState>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let authenticated = AuthenticatedRequest::extract(&state, &headers).await?;
    authenticated.validate_csrf(&headers)?;
    state
        .database
        .revoke_session(
            &authenticated.session.identity.session_id,
            &authenticated.session.identity.user_id,
            now_ms(),
            "logout",
        )
        .await?;
    let mut response = StatusCode::NO_CONTENT.into_response();
    append_set_cookie(
        response.headers_mut(),
        expired_cookie(SESSION_COOKIE, true, state.cookie_secure),
    )?;
    append_set_cookie(
        response.headers_mut(),
        expired_cookie(CSRF_COOKIE, false, state.cookie_secure),
    )?;
    Ok(response)
}

pub(crate) struct AuthenticatedRequest {
    session: AuthenticatedSession,
}

impl AuthenticatedRequest {
    pub(crate) async fn extract(state: &AppState, headers: &HeaderMap) -> Result<Self, AppError> {
        let token = cookie_value(headers, SESSION_COOKIE).ok_or(AppError::Unauthorized)?;
        let session = state
            .database
            .authenticate_session(
                &sha256(token.as_bytes()),
                state.session_durations.idle_ms,
                now_ms(),
            )
            .await?
            .ok_or(AppError::Unauthorized)?;
        Ok(Self { session })
    }

    fn validate_csrf(&self, headers: &HeaderMap) -> Result<(), AppError> {
        let cookie = cookie_value(headers, CSRF_COOKIE).ok_or(AppError::Csrf)?;
        let header = headers
            .get(CSRF_HEADER)
            .and_then(|value| value.to_str().ok())
            .ok_or(AppError::Csrf)?;
        if !constant_time_eq(cookie.as_bytes(), header.as_bytes()) {
            return Err(AppError::Csrf);
        }
        let supplied_hash = csrf_hash(&self.session.identity.session_id, header);
        if !constant_time_eq(&supplied_hash, &self.session.csrf_secret_hash) {
            return Err(AppError::Csrf);
        }
        Ok(())
    }
}

pub(crate) fn password_engine() -> PasswordEngine {
    PasswordEngine::production()
}

pub(crate) fn dummy_password_hash(
    engine: &PasswordEngine,
) -> panel_core::security::Result<Arc<str>> {
    engine
        .hash_password("dummy-password-never-used-for-authentication")
        .map(Arc::from)
}

fn validate_username(username: &str) -> Result<(), AppError> {
    let length = username.trim().chars().count();
    if length == 0 || length > 64 {
        return Err(AppError::Validation(
            "username must contain between 1 and 64 characters",
        ));
    }
    Ok(())
}

fn validate_display_name(display_name: &str) -> Result<(), AppError> {
    let length = display_name.trim().chars().count();
    if length == 0 || length > 100 {
        return Err(AppError::Validation(
            "display_name must contain between 1 and 100 characters",
        ));
    }
    Ok(())
}

fn validate_password(password: &str) -> Result<(), AppError> {
    if password.chars().count() < 12 || password.len() > 1024 {
        return Err(AppError::Validation(
            "password must contain between 12 and 1024 characters",
        ));
    }
    Ok(())
}

fn validate_login(request: &LoginRequest) -> Result<(), AppError> {
    let username_length = request.username.trim().chars().count();
    if username_length == 0 || username_length > 64 || request.password.len() > 1024 {
        return Err(AppError::Validation("invalid login request"));
    }
    Ok(())
}

fn header_string(headers: &HeaderMap, name: axum::http::header::HeaderName) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

fn cookie_value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|cookies| cookies.split(';'))
        .filter_map(|cookie| cookie.trim().split_once('='))
        .find_map(|(cookie_name, value)| (cookie_name == name).then_some(value))
}

fn session_cookie(token: &str, max_age_seconds: i64, secure: bool) -> String {
    format!(
        "{SESSION_COOKIE}={token}; Path=/; Max-Age={max_age_seconds}; HttpOnly; SameSite=Lax{}",
        secure_attribute(secure)
    )
}

fn csrf_cookie(token: &str, max_age_seconds: i64, secure: bool) -> String {
    format!(
        "{CSRF_COOKIE}={token}; Path=/; Max-Age={max_age_seconds}; SameSite=Lax{}",
        secure_attribute(secure)
    )
}

fn expired_cookie(name: &str, http_only: bool, secure: bool) -> String {
    format!(
        "{name}=; Path=/; Max-Age=0; {}SameSite=Lax{}",
        if http_only { "HttpOnly; " } else { "" },
        secure_attribute(secure)
    )
}

fn secure_attribute(secure: bool) -> &'static str {
    if secure { "; Secure" } else { "" }
}

fn append_set_cookie(headers: &mut HeaderMap, cookie: String) -> Result<(), AppError> {
    let value = HeaderValue::from_str(&cookie)
        .map_err(|_| AppError::Database(DatabaseError::InvalidState("invalid cookie".into())))?;
    headers.append(SET_COOKIE, value);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use axum::{
        Router,
        body::{Body, to_bytes},
        http::{Method, Request},
    };
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;
    use crate::router;
    use panel_core::ScriptLanguage;
    use panel_db::SessionDurations;

    const WORKER_ID: &str = "018f3000-0000-7000-8000-000000000001";

    async fn test_app(session_durations: SessionDurations) -> Router {
        let database = panel_db::Database::connect("sqlite::memory:")
            .await
            .unwrap();
        database.migrate().await.unwrap();
        database
            .upsert_worker(
                Uuid::parse_str(WORKER_ID).unwrap(),
                "test-worker",
                &[ScriptLanguage::Shell],
                "internal-test-token",
            )
            .await
            .unwrap();
        let password_engine = Arc::new(PasswordEngine::new(8, 1, 1));
        let state = AppState {
            database,
            internal_token: Arc::from("internal-test-token"),
            setup_token: Some(Arc::from(b"setup-test-token".as_slice())),
            dummy_password_hash: dummy_password_hash(&password_engine).unwrap(),
            password_engine,
            cookie_secure: false,
            session_durations,
        };
        router(state, None)
    }

    fn request(
        method: Method,
        uri: &str,
        body: Option<Value>,
        headers: &[(&str, &str)],
    ) -> Request<Body> {
        let mut builder = Request::builder().method(method).uri(uri);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        let body = body
            .map(|body| Body::from(body.to_string()))
            .unwrap_or_else(Body::empty);
        builder.body(body).unwrap()
    }

    async fn create_admin(app: &Router) {
        let response = app
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/v1/setup/admin",
                Some(json!({
                    "username": "admin",
                    "display_name": "Administrator",
                    "password": "correct horse battery staple"
                })),
                &[
                    ("content-type", "application/json"),
                    (SETUP_TOKEN_HEADER, "setup-test-token"),
                ],
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
    }

    fn set_cookie(response: &Response, name: &str) -> String {
        response
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .find(|cookie| cookie.starts_with(&format!("{name}=")))
            .unwrap()
            .to_owned()
    }

    fn cookie_pair(set_cookie: &str) -> &str {
        set_cookie.split(';').next().unwrap()
    }

    fn default_durations() -> SessionDurations {
        SessionDurations {
            idle_ms: 30_000,
            absolute_ms: 60_000,
        }
    }

    #[test]
    fn session_cookie_has_required_security_attributes() {
        let cookie = session_cookie("token", 60, true);
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("SameSite=Lax"));
        assert!(cookie.contains("Secure"));

        let csrf = csrf_cookie("token", 60, true);
        assert!(!csrf.contains("HttpOnly"));
        assert!(csrf.contains("SameSite=Lax"));
    }

    #[tokio::test]
    async fn setup_status_and_admin_endpoint_are_single_use() {
        let app = test_app(default_durations()).await;
        let response = app
            .clone()
            .oneshot(request(Method::GET, "/api/v1/setup/status", None, &[]))
            .await
            .unwrap();
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap(),
            json!({"setup_required": true})
        );

        create_admin(&app).await;

        let second = app
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/v1/setup/admin",
                Some(json!({
                    "username": "second",
                    "display_name": "Second",
                    "password": "another secure password"
                })),
                &[
                    ("content-type", "application/json"),
                    (SETUP_TOKEN_HEADER, "setup-test-token"),
                ],
            ))
            .await
            .unwrap();
        assert_eq!(second.status(), StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn login_failures_lock_the_account() {
        let app = test_app(default_durations()).await;
        create_admin(&app).await;
        let initial_login = app
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/v1/auth/login",
                Some(json!({
                    "username": "admin",
                    "password": "correct horse battery staple"
                })),
                &[("content-type", "application/json")],
            ))
            .await
            .unwrap();
        let initial_session = set_cookie(&initial_login, SESSION_COOKIE);

        for attempt in 1..=LOGIN_FAILURE_LIMIT {
            let response = app
                .clone()
                .oneshot(request(
                    Method::POST,
                    "/api/v1/auth/login",
                    Some(json!({"username": "admin", "password": "wrong password"})),
                    &[("content-type", "application/json")],
                ))
                .await
                .unwrap();
            let expected = if attempt == LOGIN_FAILURE_LIMIT {
                StatusCode::LOCKED
            } else {
                StatusCode::UNAUTHORIZED
            };
            assert_eq!(response.status(), expected);
        }

        let revoked = app
            .clone()
            .oneshot(request(
                Method::GET,
                "/api/v1/me",
                None,
                &[("cookie", cookie_pair(&initial_session))],
            ))
            .await
            .unwrap();
        assert_eq!(revoked.status(), StatusCode::UNAUTHORIZED);

        let locked = app
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/v1/auth/login",
                Some(json!({
                    "username": "admin",
                    "password": "correct horse battery staple"
                })),
                &[("content-type", "application/json")],
            ))
            .await
            .unwrap();
        assert_eq!(locked.status(), StatusCode::LOCKED);
    }

    #[tokio::test]
    async fn session_cookies_csrf_and_logout_revocation_are_enforced() {
        let app = test_app(default_durations()).await;
        create_admin(&app).await;
        let login = app
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/v1/auth/login",
                Some(json!({
                    "username": "admin",
                    "password": "correct horse battery staple"
                })),
                &[("content-type", "application/json")],
            ))
            .await
            .unwrap();
        assert_eq!(login.status(), StatusCode::OK);
        let session_cookie = set_cookie(&login, SESSION_COOKIE);
        let csrf_cookie = set_cookie(&login, CSRF_COOKIE);
        assert!(session_cookie.contains("HttpOnly"));
        assert!(session_cookie.contains("SameSite=Lax"));
        assert!(!session_cookie.contains("Secure"));
        assert!(!csrf_cookie.contains("HttpOnly"));
        let csrf_token = cookie_pair(&csrf_cookie).split_once('=').unwrap().1;
        let cookies = format!(
            "{}; {}",
            cookie_pair(&session_cookie),
            cookie_pair(&csrf_cookie)
        );

        let current = app
            .clone()
            .oneshot(request(
                Method::GET,
                "/api/v1/me",
                None,
                &[("cookie", &cookies)],
            ))
            .await
            .unwrap();
        assert_eq!(current.status(), StatusCode::OK);

        let missing_csrf = app
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/v1/auth/logout",
                None,
                &[("cookie", &cookies)],
            ))
            .await
            .unwrap();
        assert_eq!(missing_csrf.status(), StatusCode::FORBIDDEN);

        let wrong_csrf = app
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/v1/auth/logout",
                None,
                &[("cookie", &cookies), (CSRF_HEADER, "wrong-csrf-token")],
            ))
            .await
            .unwrap();
        assert_eq!(wrong_csrf.status(), StatusCode::FORBIDDEN);

        let logout = app
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/v1/auth/logout",
                None,
                &[("cookie", &cookies), (CSRF_HEADER, csrf_token)],
            ))
            .await
            .unwrap();
        assert_eq!(logout.status(), StatusCode::NO_CONTENT);

        let revoked = app
            .clone()
            .oneshot(request(
                Method::GET,
                "/api/v1/me",
                None,
                &[("cookie", &cookies)],
            ))
            .await
            .unwrap();
        assert_eq!(revoked.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn expired_session_cookie_is_rejected() {
        let app = test_app(SessionDurations {
            idle_ms: 2,
            absolute_ms: 2,
        })
        .await;
        create_admin(&app).await;
        let login = app
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/v1/auth/login",
                Some(json!({
                    "username": "admin",
                    "password": "correct horse battery staple"
                })),
                &[("content-type", "application/json")],
            ))
            .await
            .unwrap();
        let session_cookie = set_cookie(&login, SESSION_COOKIE);
        tokio::time::sleep(Duration::from_millis(5)).await;

        let expired = app
            .clone()
            .oneshot(request(
                Method::GET,
                "/api/v1/me",
                None,
                &[("cookie", cookie_pair(&session_cookie))],
            ))
            .await
            .unwrap();
        assert_eq!(expired.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn internal_worker_authentication_remains_independent_of_user_sessions() {
        let app = test_app(default_durations()).await;
        let path = format!("/internal/v1/workers/{WORKER_ID}/heartbeat");
        let rejected = app
            .clone()
            .oneshot(request(Method::POST, &path, None, &[]))
            .await
            .unwrap();
        assert_eq!(rejected.status(), StatusCode::UNAUTHORIZED);

        let accepted = app
            .clone()
            .oneshot(request(
                Method::POST,
                &path,
                None,
                &[("x-panel-internal-token", "internal-test-token")],
            ))
            .await
            .unwrap();
        assert_eq!(accepted.status(), StatusCode::NO_CONTENT);
    }
}
