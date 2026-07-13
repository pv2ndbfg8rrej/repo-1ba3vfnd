use std::{collections::BTreeMap, fs, path::PathBuf, sync::Arc};

use anyhow::Context;
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{
        HeaderMap, StatusCode,
        header::{CONTENT_TYPE, HeaderValue},
    },
    response::{IntoResponse, Response},
    routing::{any, get, post},
};
use clap::Parser;
use panel_core::{
    ClaimRunCommand, CompleteAttemptCommand, DispatchScheduleCommand, Health, NetworkCapability,
    RuntimeCapability, ScriptLanguage, SystemCapabilities,
    security::{PasswordEngine, SecretCipher, SecurityError, constant_time_eq},
};
use panel_db::{Database, DatabaseError, SessionDurations};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tower_http::{
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};
use tracing::{error, info};
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

mod auth;

#[derive(Debug, Parser)]
#[command(version, about = "Rust Script Panel API technical spike")]
struct Arguments {
    #[arg(long, env = "PANEL_LISTEN", default_value = "0.0.0.0:8080")]
    listen: String,
    #[arg(
        long,
        env = "PANEL_DATABASE_URL",
        default_value = "sqlite://data/panel.db"
    )]
    database_url: String,
    #[arg(long, env = "PANEL_INTERNAL_TOKEN")]
    internal_token: String,
    #[arg(long, env = "PANEL_SETUP_TOKEN_FILE")]
    setup_token_file: Option<PathBuf>,
    #[arg(long, env = "PANEL_MASTER_KEY_FILE")]
    master_key_file: Option<PathBuf>,
    #[arg(long, env = "PANEL_COOKIE_SECURE", default_value_t = true)]
    cookie_secure: bool,
    #[arg(
        long,
        env = "PANEL_SESSION_IDLE_MS",
        default_value_t = 30 * 60 * 1000
    )]
    session_idle_ms: i64,
    #[arg(
        long,
        env = "PANEL_SESSION_ABSOLUTE_MS",
        default_value_t = 7 * 24 * 60 * 60 * 1000
    )]
    session_absolute_ms: i64,
    #[arg(long, env = "PANEL_BOOTSTRAP_WORKER_ID")]
    bootstrap_worker_id: Option<Uuid>,
    #[arg(
        long,
        env = "PANEL_BOOTSTRAP_WORKER_NAME",
        default_value = "portable-worker"
    )]
    bootstrap_worker_name: String,
    #[arg(long, env = "PANEL_WEB_DIST")]
    web_dist: Option<PathBuf>,
}

#[derive(Clone)]
pub(crate) struct AppState {
    pub(crate) database: Database,
    pub(crate) internal_token: Arc<str>,
    pub(crate) setup_token: Option<Arc<[u8]>>,
    pub(crate) password_engine: Arc<PasswordEngine>,
    pub(crate) dummy_password_hash: Arc<str>,
    pub(crate) cookie_secure: bool,
    pub(crate) session_durations: SessionDurations,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("panel_api=info,tower_http=info")),
        )
        .init();
    let arguments = Arguments::parse();
    let database = Database::connect(&arguments.database_url)
        .await
        .context("connect to SQLite")?;
    database
        .migrate()
        .await
        .context("run database migrations")?;
    let setup_token = arguments
        .setup_token_file
        .as_deref()
        .map(read_secret_file)
        .transpose()
        .context("read setup token file")?
        .map(Arc::from);
    if let Some(path) = arguments.master_key_file.as_deref() {
        let cipher = SecretCipher::from_file(path).context("read master key file")?;
        info!(
            key_version = cipher.active_version(),
            "master keyring loaded"
        );
    }
    let password_engine = Arc::new(auth::password_engine());
    let dummy_password_hash = auth::dummy_password_hash(&password_engine)?;
    if let Some(worker_id) = arguments.bootstrap_worker_id {
        database
            .upsert_worker(
                worker_id,
                &arguments.bootstrap_worker_name,
                &[
                    ScriptLanguage::Shell,
                    ScriptLanguage::Python,
                    ScriptLanguage::Javascript,
                    ScriptLanguage::Typescript,
                ],
                &arguments.internal_token,
            )
            .await
            .context("bootstrap portable worker")?;
    }
    let state = AppState {
        database,
        internal_token: Arc::from(arguments.internal_token),
        setup_token,
        password_engine,
        dummy_password_hash,
        cookie_secure: arguments.cookie_secure,
        session_durations: SessionDurations {
            idle_ms: arguments.session_idle_ms,
            absolute_ms: arguments.session_absolute_ms,
        },
    };
    let app = router(state, arguments.web_dist);
    let listener = tokio::net::TcpListener::bind(&arguments.listen)
        .await
        .with_context(|| format!("bind API listener on {}", arguments.listen))?;
    info!(address = %arguments.listen, "API listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("serve API")
}

fn router(state: AppState, web_dist: Option<PathBuf>) -> Router {
    let public = Router::new()
        .route("/api/v1/system/health", get(health))
        .route("/api/v1/system/capabilities", get(capabilities))
        .route("/api/v1/setup/status", get(auth::setup_status))
        .route("/api/v1/setup/admin", post(auth::setup_admin))
        .route("/api/v1/auth/login", post(auth::login))
        .route("/api/v1/auth/logout", post(auth::logout))
        .route("/api/v1/me", get(auth::current_user));
    let internal = Router::new()
        .route("/internal/v1/scheduler/dispatch", post(dispatch_schedule))
        .route("/internal/v1/leases/recover", post(recover_leases))
        .route(
            "/internal/v1/workers/{worker_id}/heartbeat",
            post(worker_heartbeat),
        )
        .route("/internal/v1/workers/{worker_id}/claims", post(claim_run))
        .route(
            "/internal/v1/workers/{worker_id}/attempts/{attempt_id}/complete",
            post(complete_attempt),
        );
    let app = public
        .merge(internal)
        .route("/api", any(not_found))
        .route("/api/{*path}", any(not_found))
        .route("/internal", any(not_found))
        .route("/internal/{*path}", any(not_found))
        .with_state(state)
        .layer(TraceLayer::new_for_http());
    if let Some(web_dist) = web_dist {
        let index = web_dist.join("index.html");
        app.fallback_service(ServeDir::new(web_dist).not_found_service(ServeFile::new(index)))
    } else {
        app
    }
}

async fn not_found() -> StatusCode {
    StatusCode::NOT_FOUND
}

async fn health(State(state): State<AppState>) -> Result<Json<Health>, AppError> {
    state.database.health_check().await?;
    Ok(Json(Health {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
        database: "ok",
    }))
}

async fn capabilities() -> Json<SystemCapabilities> {
    let mut network_modes = BTreeMap::new();
    network_modes.insert(
        "none",
        NetworkCapability {
            supported: false,
            enforcement: "fail_closed",
            reason: Some("per-run network namespaces are not implemented in the executor spike"),
        },
    );
    network_modes.insert(
        "internet",
        NetworkCapability {
            supported: false,
            enforcement: "fail_closed",
            reason: Some("LAN and host egress filtering is not implemented in the portable spike"),
        },
    );
    network_modes.insert(
        "internal",
        NetworkCapability {
            supported: false,
            enforcement: "fail_closed",
            reason: Some("per-task internal allowlists are not implemented in the spike"),
        },
    );
    Json(SystemCapabilities {
        architecture: std::env::consts::ARCH,
        deployment_profile: "portable_worker",
        network_modes,
        runtimes: [
            ScriptLanguage::Shell,
            ScriptLanguage::Python,
            ScriptLanguage::Javascript,
            ScriptLanguage::Typescript,
        ]
        .into_iter()
        .map(|language| RuntimeCapability {
            language,
            available: false,
        })
        .collect(),
    })
}

async fn dispatch_schedule(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(command): Json<DispatchScheduleCommand>,
) -> Result<impl IntoResponse, AppError> {
    authorize(&state, &headers)?;
    let outcome = state.database.dispatch_schedule(command).await?;
    Ok((StatusCode::ACCEPTED, Json(outcome)))
}

#[derive(Debug, Deserialize)]
struct ClaimRequest {
    #[serde(default = "default_lease_duration_ms")]
    lease_duration_ms: i64,
}

fn default_lease_duration_ms() -> i64 {
    30_000
}

async fn claim_run(
    State(state): State<AppState>,
    Path(worker_id): Path<Uuid>,
    headers: HeaderMap,
    Json(request): Json<ClaimRequest>,
) -> Result<Response, AppError> {
    authorize(&state, &headers)?;
    let claim = state
        .database
        .claim_run(ClaimRunCommand {
            worker_id,
            lease_duration_ms: request.lease_duration_ms,
        })
        .await?;
    Ok(match claim {
        Some(claim) => Json(claim).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    })
}

async fn worker_heartbeat(
    State(state): State<AppState>,
    Path(worker_id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<StatusCode, AppError> {
    authorize(&state, &headers)?;
    state.database.heartbeat_worker(worker_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct CompleteRequest {
    lease_token: String,
    exit_code: i32,
}

async fn complete_attempt(
    State(state): State<AppState>,
    Path((worker_id, attempt_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    Json(request): Json<CompleteRequest>,
) -> Result<impl IntoResponse, AppError> {
    authorize(&state, &headers)?;
    let outcome = state
        .database
        .complete_attempt(CompleteAttemptCommand {
            worker_id,
            attempt_id,
            lease_token: request.lease_token,
            exit_code: request.exit_code,
        })
        .await?;
    Ok(Json(outcome))
}

async fn recover_leases(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, AppError> {
    authorize(&state, &headers)?;
    Ok(Json(state.database.recover_expired_leases().await?))
}

fn authorize(state: &AppState, headers: &HeaderMap) -> Result<(), AppError> {
    let supplied = headers
        .get("x-panel-internal-token")
        .map(HeaderValue::as_bytes);
    if supplied.is_some_and(|supplied| constant_time_eq(supplied, state.internal_token.as_bytes()))
    {
        Ok(())
    } else {
        Err(AppError::Unauthorized)
    }
}

#[derive(Debug)]
enum AppError {
    Database(DatabaseError),
    Security(SecurityError),
    Unauthorized,
    Forbidden,
    Csrf,
    AccountLocked,
    SetupComplete,
    SetupTokenUnavailable,
    Validation(&'static str),
}

impl From<DatabaseError> for AppError {
    fn from(error: DatabaseError) -> Self {
        Self::Database(error)
    }
}

impl From<SecurityError> for AppError {
    fn from(error: SecurityError) -> Self {
        Self::Security(error)
    }
}

#[derive(Debug, Serialize)]
struct Problem {
    r#type: &'static str,
    title: &'static str,
    status: u16,
    code: &'static str,
    detail: String,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, title, code, detail) = match self {
            Self::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                "Unauthorized",
                "unauthorized",
                "Valid authentication is required".into(),
            ),
            Self::Forbidden => (
                StatusCode::FORBIDDEN,
                "Forbidden",
                "forbidden",
                "The authenticated user lacks the required permission".into(),
            ),
            Self::Csrf => (
                StatusCode::FORBIDDEN,
                "CSRF validation failed",
                "csrf_failed",
                "The CSRF cookie and header must match the authenticated session".into(),
            ),
            Self::AccountLocked => (
                StatusCode::LOCKED,
                "Account locked",
                "account_locked",
                "The account is temporarily locked".into(),
            ),
            Self::SetupComplete => (
                StatusCode::CONFLICT,
                "Setup already completed",
                "setup_complete",
                "The first administrator can only be created while no users exist".into(),
            ),
            Self::SetupTokenUnavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                "Setup unavailable",
                "setup_token_unavailable",
                "A setup token file is required before creating the first administrator".into(),
            ),
            Self::Validation(detail) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "Validation failed",
                "validation_failed",
                detail.into(),
            ),
            Self::Database(DatabaseError::SetupComplete) => {
                return Self::SetupComplete.into_response();
            }
            Self::Database(DatabaseError::AccountLocked) => {
                return Self::AccountLocked.into_response();
            }
            Self::Database(DatabaseError::PermissionDenied(_)) => {
                return Self::Forbidden.into_response();
            }
            Self::Database(DatabaseError::LastAdmin) => (
                StatusCode::CONFLICT,
                "Last administrator required",
                "last_admin_required",
                "The operation would remove the last effective administrator".into(),
            ),
            Self::Database(DatabaseError::NotFound) => (
                StatusCode::NOT_FOUND,
                "Not found",
                "not_found",
                "The requested resource was not found".into(),
            ),
            Self::Database(error) => {
                error!(%error, "database request failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Database operation failed",
                    "database_error",
                    "The operation could not be completed".into(),
                )
            }
            Self::Security(error) => {
                error!(%error, "security operation failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Security operation failed",
                    "security_error",
                    "The operation could not be completed".into(),
                )
            }
        };
        let mut response = (
            status,
            Json(Problem {
                r#type: "about:blank",
                title,
                status: status.as_u16(),
                code,
                detail,
            }),
        )
            .into_response();
        response.headers_mut().insert(
            CONTENT_TYPE,
            HeaderValue::from_static("application/problem+json"),
        );
        response
    }
}

fn read_secret_file(path: &std::path::Path) -> anyhow::Result<Vec<u8>> {
    let mut secret = fs::read(path)?;
    while secret
        .last()
        .is_some_and(|byte| matches!(byte, b'\n' | b'\r'))
    {
        secret.pop();
    }
    if secret.is_empty() {
        anyhow::bail!("secret file is empty");
    }
    Ok(secret)
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("install Ctrl+C handler");
    };
    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("install SIGTERM handler")
            .recv()
            .await;
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    info!("{}", json!({"event": "shutdown"}));
}
