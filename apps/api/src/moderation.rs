//! Automatic publication and manual review share the upload's transaction boundary.
pub(crate) mod review;

use crate::domain::lettering::entity::LetteringStatus;
use sqlx::{PgConnection, PgPool};
use tokio::sync::broadcast;
use uuid::Uuid;

pub(crate) struct AnalysisResult {
    pub text: Option<String>,
    pub palette: serde_json::Value,
    pub style: String,
    pub script: Option<String>,
}

/// Run before the upload and its receipt commit. An insert trigger may have already reviewed it.
pub(crate) async fn approve_new_upload(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<LetteringStatus, sqlx::Error> {
    let status = sqlx::query_scalar(
        "UPDATE letterings SET status='APPROVED', updated_at=NOW()
        WHERE id=$1 AND status='PENDING' AND moderated_at IS NULL RETURNING status::text",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(status) = status {
        return Ok(status);
    }
    sqlx::query_scalar("SELECT status::text FROM letterings WHERE id=$1")
        .bind(id)
        .fetch_one(conn)
        .await
}

/// The caller acknowledges the current analysis lease in this transaction.
pub(crate) async fn approve_analysis(
    conn: &mut PgConnection,
    id: Uuid,
    analysis: &AnalysisResult,
) -> anyhow::Result<bool> {
    let style_confidence: Option<f32> = None;
    let result = sqlx::query!(
            "UPDATE letterings SET detected_text = $1, ml_color_palette = $2, ml_style = $3, ml_script = $4, ml_confidence = $5, status = 'APPROVED', updated_at = NOW() WHERE id = $6 AND status = 'PENDING' AND moderated_at IS NULL",
            analysis.text.as_deref(), &analysis.palette, &analysis.style, analysis.script.as_deref(), style_confidence, id
        )
        .execute(conn)
        .await
        .map_err(|e| anyhow::anyhow!(
            "Failed to persist ML results for lettering {}: {}",
            id, e
        ))?;

    Ok(result.rows_affected() == 1)
}

/// Only legacy uploads without a job qualify. A failed job needs retry or review.
pub(crate) async fn approve_unassigned(
    db: &PgPool,
    minutes: i64,
    limit: i64,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "WITH stale AS (
            SELECT l.id FROM letterings l
            WHERE l.status='PENDING' AND l.moderated_at IS NULL
              AND l.created_at < NOW() - ($1::int * INTERVAL '1 minute')
              AND NOT EXISTS (SELECT 1 FROM analysis_jobs j WHERE j.lettering_id=l.id)
              AND NOT EXISTS (SELECT 1 FROM upload_requests r WHERE r.lettering_id=l.id AND r.analysis_requested)
            ORDER BY l.created_at, l.id LIMIT $2 FOR UPDATE OF l SKIP LOCKED
        )
        UPDATE letterings SET status='APPROVED', updated_at=NOW(), moderation_reason='Age policy'
        WHERE id IN (SELECT id FROM stale) AND status='PENDING' AND moderated_at IS NULL RETURNING id")
        .bind(minutes).bind(limit).fetch_all(db).await
}

pub(crate) fn notify_published(feed: &broadcast::Sender<String>, id: Uuid) {
    let _ = feed.send(serde_json::json!({"type":"PROCESSED","id":id}).to_string());
}
