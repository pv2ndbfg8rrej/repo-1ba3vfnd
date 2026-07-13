use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use anyhow::Context;
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{any, get, post},
};
use clap::Parser;
use panel_core::{
    ClaimRunCommand, CompleteAttemptCommand, DispatchScheduleCommand, Health, NetworkCapability,
    RuntimeCapability, ScriptLanguage, SystemCapabilities,
};
use panel_db::{Database, DatabaseError};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tower_http::{
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};
use tracing::{error, info};
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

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
struct AppState {
    database: Database,
    internal_token: Arc<str>,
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
        .route("/api/v1/system/capabilities", get(capabilities));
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
        .and_then(|value| value.to_str().ok());
    if supplied == Some(state.internal_token.as_ref()) {
        Ok(())
    } else {
        Err(AppError::Unauthorized)
    }
}

#[derive(Debug)]
enum AppError {
    Database(DatabaseError),
    Unauthorized,
}

impl From<DatabaseError> for AppError {
    fn from(error: DatabaseError) -> Self {
        Self::Database(error)
    }
}

#[derive(Debug, Serialize)]
struct Problem {
    r#type: &'static str,
    title: &'static str,
    status: u16,
    detail: String,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, title, detail) = match self {
            Self::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                "Unauthorized",
                "A valid internal worker token is required".into(),
            ),
            Self::Database(error) => {
                error!(%error, "database request failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Database operation failed",
                    "The operation could not be completed".into(),
                )
            }
        };
        (
            status,
            Json(Problem {
                r#type: "about:blank",
                title,
                status: status.as_u16(),
                detail,
            }),
        )
            .into_response()
    }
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
