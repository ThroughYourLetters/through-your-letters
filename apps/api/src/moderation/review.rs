use sqlx::PgPool;
use uuid::Uuid;

pub(crate) enum ReviewError {
    Database(sqlx::Error),
    NotFound,
    OwnerChanged,
    Revoked,
}

impl From<sqlx::Error> for ReviewError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

/// Recheck the session and publication while writing. A pending report must
/// never undo a moderator's rejection or report an owner's private preview.
pub(crate) async fn report(
    db: &PgPool,
    id: Uuid,
    reporter: Uuid,
    version: i64,
    reason: &str,
) -> Result<(), ReviewError> {
    let mut tx = db.begin().await?;
    sqlx::query(
        "SELECT id FROM users WHERE id=$1 AND session_version=$2 AND deleted_at IS NULL FOR SHARE",
    )
    .bind(reporter)
    .bind(version)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ReviewError::Revoked)?;
    let result = sqlx::query(
        "UPDATE letterings SET report_count = report_count + 1,
            report_reasons = report_reasons || jsonb_build_array($2::text),
            status = CASE WHEN report_count + 1 >= 3 THEN 'REPORTED' ELSE status END,
            updated_at = NOW()
        WHERE id=$1 AND status='APPROVED'
          AND EXISTS (SELECT 1 FROM discoverable_letterings WHERE id=$1)",
    )
    .bind(id)
    .bind(reason)
    .execute(&mut *tx)
    .await?;
    if result.rows_affected() != 1 {
        return Err(ReviewError::NotFound);
    }
    tx.commit().await?;
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) enum LetteringAction {
    Approve,
    Reject,
    Keep,
    Delete,
}

impl LetteringAction {
    fn audit(self, bulk: bool) -> &'static str {
        match (self, bulk) {
            (Self::Approve, false) => "APPROVE_LETTERING",
            (Self::Approve, true) => "BULK_APPROVE_LETTERING",
            (Self::Reject, false) => "REJECT_LETTERING",
            (Self::Reject, true) => "BULK_REJECT_LETTERING",
            (Self::Keep, false) => "CLEAR_REPORTS",
            (Self::Keep, true) => "BULK_CLEAR_REPORTS",
            (Self::Delete, false) => "DELETE_LETTERING",
            (Self::Delete, true) => "BULK_DELETE_LETTERING",
        }
    }
}

/// Commit each decision with its audit and owner notification, including in a bulk request.
pub(crate) async fn apply_lettering_action(
    db: &PgPool,
    id: Uuid,
    actor: &str,
    action: LetteringAction,
    reason: &str,
    bulk: bool,
) -> Result<(), ReviewError> {
    let (transition, notification, title, body) = match action {
        LetteringAction::Approve => (
            Some((
                "APPROVED",
                if bulk {
                    "Approved by bulk moderation"
                } else {
                    "Approved by moderation"
                },
            )),
            "MODERATION_APPROVED",
            "Your upload was approved",
            "Your lettering contribution has been approved and is now publicly visible.",
        ),
        LetteringAction::Reject => (
            Some(("REJECTED", reason)),
            "MODERATION_REJECTED",
            "Your upload was rejected",
            "Your lettering contribution was rejected by moderation.",
        ),
        LetteringAction::Keep => (
            Some(("APPROVED", "Reports cleared after moderator review")),
            "REPORTS_CLEARED",
            "Reports cleared on your upload",
            "Moderator reviewed and cleared reports on your lettering contribution.",
        ),
        LetteringAction::Delete => (
            None,
            "MODERATION_DELETED",
            "Your upload was deleted",
            "Your lettering contribution was removed by moderation.",
        ),
    };
    let mut tx = db.begin().await?;
    // Lock the account before the upload, matching account deletion and metadata edits.
    let locked_owner = sqlx::query_scalar::<_, Uuid>("SELECT u.id FROM users u JOIN letterings l ON l.user_id=u.id WHERE l.id=$1 AND u.deleted_at IS NULL FOR KEY SHARE OF u")
        .bind(id).fetch_optional(&mut *tx).await?;
    let owner = sqlx::query_scalar::<_, Option<Uuid>>(
        "SELECT user_id FROM letterings WHERE id=$1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ReviewError::NotFound)?;
    if owner.is_some() && owner != locked_owner {
        return Err(ReviewError::OwnerChanged);
    }
    if let Some((status, moderation_reason)) = transition {
        sqlx::query("UPDATE letterings
            SET status=$2, moderation_reason=$3, moderated_by=$4, moderated_at=NOW(), updated_at=NOW(),
                report_count=CASE WHEN $5 THEN 0 ELSE report_count END,
                report_reasons=CASE WHEN $5 THEN '[]'::jsonb ELSE report_reasons END
            WHERE id=$1")
            .bind(id).bind(status).bind(moderation_reason).bind(actor).bind(matches!(action, LetteringAction::Keep))
            .execute(&mut *tx).await?;
    }
    let metadata = if matches!(action, LetteringAction::Reject) {
        serde_json::json!({"reason":reason})
    } else {
        serde_json::json!({})
    };
    sqlx::query("INSERT INTO admin_audit_logs(id,admin_sub,action,lettering_id,metadata) VALUES($1,$2,$3,$4,$5)")
        .bind(Uuid::now_v7()).bind(actor).bind(action.audit(bulk)).bind(id).bind(&metadata)
        .execute(&mut *tx).await?;
    if let Some(owner) = owner {
        let mut metadata = metadata;
        metadata["lettering_id"] = serde_json::json!(id);
        sqlx::query("INSERT INTO notifications(id,user_id,type,title,body,metadata) VALUES($1,$2,$3,$4,$5,$6)")
            .bind(Uuid::now_v7()).bind(owner).bind(notification).bind(title).bind(body).bind(metadata)
            .execute(&mut *tx).await?;
    }
    if matches!(action, LetteringAction::Delete) {
        sqlx::query!("DELETE FROM letterings WHERE id = $1", id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
