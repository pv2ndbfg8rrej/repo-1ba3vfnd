use std::time::Duration;

use anyhow::Context;
use clap::Parser;
use panel_core::{ClaimedRun, CompletionOutcome};
use reqwest::{Client, StatusCode, header::HeaderValue};
use serde::Serialize;
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

#[derive(Debug, Parser)]
#[command(version, about = "Portable Rust Script Panel worker spike")]
struct Arguments {
    #[arg(long, env = "PANEL_API_URL", default_value = "http://127.0.0.1:8080")]
    api_url: String,
    #[arg(long, env = "PANEL_WORKER_ID")]
    worker_id: Uuid,
    #[arg(long, env = "PANEL_INTERNAL_TOKEN")]
    internal_token: String,
    #[arg(long, env = "PANEL_WORKER_POLL_MS", default_value_t = 2000)]
    poll_ms: u64,
    #[arg(long, env = "PANEL_WORKER_ONCE", default_value_t = false)]
    once: bool,
}

struct WorkerClient {
    client: Client,
    api_url: String,
    worker_id: Uuid,
    token: HeaderValue,
}

#[derive(Serialize)]
struct ClaimRequest {
    lease_duration_ms: i64,
}

#[derive(Serialize)]
struct CompleteRequest<'a> {
    lease_token: &'a str,
    exit_code: i32,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("panel_worker=info")),
        )
        .init();
    let arguments = Arguments::parse();
    let worker = WorkerClient {
        client: Client::builder().build().context("build HTTP client")?,
        api_url: arguments.api_url.trim_end_matches('/').to_owned(),
        worker_id: arguments.worker_id,
        token: HeaderValue::from_str(&arguments.internal_token)
            .context("internal token is not a valid HTTP header value")?,
    };

    loop {
        worker.heartbeat().await?;
        if let Some(claim) = worker.claim().await? {
            info!(
                run_id = %claim.run_id,
                attempt_id = %claim.attempt_id,
                language = claim.language.as_str(),
                "claimed run; executor intentionally stubbed by technical spike"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
            let completion = worker.complete(&claim, 0).await?;
            info!(run_id = %completion.run_id, status = completion.status, "completed spike run");
        }
        if arguments.once {
            break;
        }
        tokio::time::sleep(Duration::from_millis(arguments.poll_ms)).await;
    }
    Ok(())
}

impl WorkerClient {
    async fn heartbeat(&self) -> anyhow::Result<()> {
        self.client
            .post(format!(
                "{}/internal/v1/workers/{}/heartbeat",
                self.api_url, self.worker_id
            ))
            .header("x-panel-internal-token", self.token.clone())
            .send()
            .await
            .context("send worker heartbeat")?
            .error_for_status()
            .context("worker heartbeat rejected")?;
        Ok(())
    }

    async fn claim(&self) -> anyhow::Result<Option<ClaimedRun>> {
        let response = self
            .client
            .post(format!(
                "{}/internal/v1/workers/{}/claims",
                self.api_url, self.worker_id
            ))
            .header("x-panel-internal-token", self.token.clone())
            .json(&ClaimRequest {
                lease_duration_ms: 30_000,
            })
            .send()
            .await
            .context("request run claim")?;
        if response.status() == StatusCode::NO_CONTENT {
            return Ok(None);
        }
        if !response.status().is_success() {
            warn!(status = %response.status(), "run claim rejected");
        }
        Ok(Some(
            response
                .error_for_status()
                .context("run claim rejected")?
                .json()
                .await
                .context("decode claimed run")?,
        ))
    }

    async fn complete(
        &self,
        claim: &ClaimedRun,
        exit_code: i32,
    ) -> anyhow::Result<CompletionOutcome> {
        self.client
            .post(format!(
                "{}/internal/v1/workers/{}/attempts/{}/complete",
                self.api_url, self.worker_id, claim.attempt_id
            ))
            .header("x-panel-internal-token", self.token.clone())
            .json(&CompleteRequest {
                lease_token: &claim.lease_token,
                exit_code,
            })
            .send()
            .await
            .context("complete run attempt")?
            .error_for_status()
            .context("run completion rejected")?
            .json()
            .await
            .context("decode completion response")
    }
}
