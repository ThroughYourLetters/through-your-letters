use super::super::state::AppState;
use crate::infrastructure::monitoring::HttpMetricsSnapshot;
use axum::{Json, extract::State};
use serde::Serialize;
use ts_rs::TS;

#[derive(Serialize, TS, sqlx::FromRow)]
pub struct JobSummary {
    #[ts(type = "number")]
    analysis_failed: i64,
    #[ts(type = "number")]
    cleanup_failed: i64,
    oldest_analysis_wait_seconds: Option<f64>,
    oldest_cleanup_wait_seconds: Option<f64>,
}

#[derive(Serialize, TS)]
pub struct OperationalSnapshot {
    #[serde(flatten)]
    http: HttpMetricsSnapshot,
    #[ts(type = "number")]
    cache_hits: u64,
    #[ts(type = "number")]
    cache_loads: u64,
    pool_size: u32,
    pool_idle: usize,
    jobs: Option<JobSummary>,
}

/// A database outage must not hide the counters needed to diagnose it.
pub async fn metrics(State(state): State<AppState>) -> Json<OperationalSnapshot> {
    let jobs = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        sqlx::query_as::<_, JobSummary>(
            "SELECT
              (SELECT count(*) FROM analysis_jobs WHERE state='failed') AS analysis_failed,
              (SELECT count(*) FROM storage_cleanup WHERE state='failed') AS cleanup_failed,
              (SELECT extract(epoch FROM now()-min(available_at))::float8 FROM analysis_jobs
                 WHERE state='ready' AND available_at<=now()) AS oldest_analysis_wait_seconds,
              (SELECT extract(epoch FROM now()-min(available_at))::float8 FROM storage_cleanup
                 WHERE state='ready' AND available_at<=now()) AS oldest_cleanup_wait_seconds",
        )
        .fetch_one(&state.db),
    )
    .await
    .ok()
    .and_then(Result::ok);
    let (cache_hits, cache_loads) = state.cache.counts().await;
    Json(OperationalSnapshot {
        http: state.metrics.snapshot(),
        cache_hits,
        cache_loads,
        pool_size: state.db.size(),
        pool_idle: state.db.num_idle(),
        jobs,
    })
}
