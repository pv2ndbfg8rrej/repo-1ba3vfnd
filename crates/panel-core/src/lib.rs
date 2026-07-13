use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DispatchScheduleCommand {
    pub schedule_id: Uuid,
    pub scheduled_for_ms: i64,
    pub next_run_at_ms: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum DispatchOutcome {
    Enqueued { run_id: Uuid },
    NotDue,
    AlreadyDispatched { run_id: Uuid },
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ClaimRunCommand {
    pub worker_id: Uuid,
    pub lease_duration_ms: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ClaimedRun {
    pub run_id: Uuid,
    pub attempt_id: Uuid,
    pub attempt_number: i64,
    pub lease_token: String,
    pub lease_expires_at_ms: i64,
    pub language: ScriptLanguage,
    pub runtime_snapshot: serde_json::Value,
    pub command_args: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CompleteAttemptCommand {
    pub worker_id: Uuid,
    pub attempt_id: Uuid,
    pub lease_token: String,
    pub exit_code: i32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CompletionOutcome {
    pub run_id: Uuid,
    pub status: String,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ScriptLanguage {
    Shell,
    Python,
    Javascript,
    Typescript,
}

impl ScriptLanguage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shell => "shell",
            Self::Python => "python",
            Self::Javascript => "javascript",
            Self::Typescript => "typescript",
        }
    }
}

impl TryFrom<&str> for ScriptLanguage {
    type Error = String;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value {
            "shell" => Ok(Self::Shell),
            "python" => Ok(Self::Python),
            "javascript" => Ok(Self::Javascript),
            "typescript" => Ok(Self::Typescript),
            _ => Err(format!("unsupported script language: {value}")),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WorkerHeartbeat {
    pub active_run_count: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RecoveryOutcome {
    pub recovered_attempts: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Health {
    pub status: &'static str,
    pub version: &'static str,
    pub database: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetworkCapability {
    pub supported: bool,
    pub enforcement: &'static str,
    pub reason: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RuntimeCapability {
    pub language: ScriptLanguage,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemCapabilities {
    pub architecture: &'static str,
    pub deployment_profile: &'static str,
    pub network_modes: std::collections::BTreeMap<&'static str, NetworkCapability>,
    pub runtimes: Vec<RuntimeCapability>,
}

pub fn now_ms() -> i64 {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock must be after Unix epoch");
    i64::try_from(duration.as_millis()).expect("Unix timestamp must fit in i64")
}
