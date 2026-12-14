use crate::moderation::review::{LetteringAction, apply_lettering_action};
use crate::presentation::http::bounded_json::LimitedJson;
use axum::{
    Json,
    extract::{Extension, Path, Query, State},
    http::StatusCode,
};
use chrono::{DateTime, Utc};
use jsonwebtoken::{EncodingKey, Header, encode};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, Postgres, QueryBuilder};
use ts_rs::TS;
use uuid::Uuid;

use crate::presentation::http::{
    bounded_json::BoundedJson,
    errors::AppError,
    middleware::{admin::AdminClaims, client_ip::ClientIp, rate_limit::enforce},
    state::AppState,
};

async fn log_admin_action(
    state: &AppState,
    admin_sub: &str,
    action: &str,
    lettering_id: Option<Uuid>,
    metadata: serde_json::Value,
) {
    if sqlx::query(
        "INSERT INTO admin_audit_logs (id, admin_sub, action, lettering_id, metadata) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(admin_sub)
    .bind(action)
    .bind(lettering_id)
    .bind(metadata)
    .execute(&state.db)
    .await.is_err()
    {
        tracing::error!(lettering_id = ?lettering_id, "Failed to record admin audit action");
    }
}

// --- DTOs ---

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct LoginResponse {
    pub token: String,
}

#[derive(Debug, Deserialize)]
pub struct ModerationQuery {
    #[serde(default = "default_status")]
    pub status: String,
    pub limit: Option<i64>,
    #[serde(default)]
    pub offset: i64,
}

fn default_status() -> String {
    "ALL".to_string()
}

#[derive(Debug, Deserialize)]
pub struct AuditLogsQuery {
    pub action: Option<String>,
    pub country_code: Option<String>,
    pub lettering_id: Option<Uuid>,
    pub limit: Option<i64>,
    #[serde(default)]
    pub offset: i64,
}

#[derive(Debug, Serialize, TS)]
pub struct ModerationItem {
    pub id: Uuid,
    pub image_url: String,
    pub thumbnail_small: Option<String>,
    pub contributor_tag: String,
    pub pin_code: String,
    pub detected_text: Option<String>,
    pub description: Option<String>,
    pub status: String,
    pub likes_count: i32,
    pub comments_count: i32,
    pub report_count: i32,
    #[ts(type = "Array<string>")]
    pub report_reasons: serde_json::Value,
    pub cultural_context: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, TS)]
pub struct ModerationQueueResponse {
    pub items: Vec<ModerationItem>,
    #[ts(type = "number")]
    pub total: i64,
}

#[derive(Debug, Serialize, FromRow, TS)]
pub struct AdminAuditLogItem {
    pub id: Uuid,
    pub admin_sub: String,
    pub action: String,
    pub lettering_id: Option<Uuid>,
    #[ts(type = "Record<string, unknown>")]
    pub metadata: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, TS)]
pub struct AdminAuditLogsResponse {
    pub items: Vec<AdminAuditLogItem>,
    #[ts(type = "number")]
    pub total: i64,
    #[ts(type = "number")]
    pub limit: i64,
    #[ts(type = "number")]
    pub offset: i64,
}

#[derive(Debug, Serialize, TS)]
pub struct StatsResponse {
    #[ts(type = "number")]
    pub total_uploads: i64,
    #[ts(type = "number")]
    pub pending_approvals: i64,
    #[ts(type = "number")]
    pub approved: i64,
    #[ts(type = "number")]
    pub rejected: i64,
    #[ts(type = "number")]
    pub total_cities: i64,
    #[ts(type = "number")]
    pub total_likes: i64,
    #[ts(type = "number")]
    pub total_comments: i64,
}

#[derive(Debug, Deserialize)]
pub struct RejectRequest {
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct BulkLetteringActionRequest {
    pub ids: Vec<Uuid>,
    pub action: String,
    pub reason: Option<String>,
}

#[derive(Debug, Serialize, TS)]
pub struct BulkActionFailure {
    pub id: Uuid,
    pub error: String,
}

#[derive(Debug, Serialize, TS)]
pub struct BulkActionResponse {
    pub requested: usize,
    pub processed: usize,
    pub failed: usize,
    pub failed_items: Vec<BulkActionFailure>,
}

// --- Handlers ---

pub async fn login(
    State(state): State<AppState>,
    Extension(ClientIp(ip)): Extension<ClientIp>,
    BoundedJson(body): BoundedJson<LoginRequest>,
) -> Result<Json<LoginResponse>, AppError> {
    enforce(
        &state,
        &format!("admin-login:{ip}"),
        &state.config.limits.security.admin_login,
    )
    .await?;
    // Validate email
    if body.email != state.config.admin_email {
        return Err(AppError::Forbidden("Invalid credentials".to_string()));
    }

    // Verify password against bcrypt hash
    let valid = state
        .passwords
        .verify(body.password, state.config.admin_password_hash.clone())
        .await?;

    if !valid {
        return Err(AppError::Forbidden("Invalid credentials".to_string()));
    }

    // Issue JWT valid for 24 hours, signed with the dedicated admin secret
    let exp = (chrono::Utc::now()
        + chrono::Duration::seconds(state.config.limits.auth.admin_token_seconds.into()))
    .timestamp() as usize;
    let claims = AdminClaims {
        sub: body.email.clone(),
        exp,
        aud: "admin".to_string(),
    };

    let token = encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(state.config.admin_jwt_secret.as_bytes()),
    )
    .map_err(AppError::internal)?;

    log_admin_action(
        &state,
        &body.email,
        "ADMIN_LOGIN",
        None,
        serde_json::json!({}),
    )
    .await;

    tracing::info!("Admin login successful");
    Ok(Json(LoginResponse { token }))
}

pub async fn get_moderation_queue(
    State(state): State<AppState>,
    Query(params): Query<ModerationQuery>,
) -> Result<Json<ModerationQueueResponse>, AppError> {
    let page = crate::presentation::http::pagination::Page::from_limits(
        params.limit,
        params.offset,
        &state.config.limits.pages.moderation,
        &state.config.limits.pagination,
    )?;

    let status_filter = params.status.to_uppercase();
    let safe_limit = page.limit();
    let safe_offset = page.offset();

    let (items, total) = if status_filter == "ALL" {
        let items = sqlx::query_as!(
            ModerationItem,
            r#"SELECT id, image_url, thumbnail_small, contributor_tag, pin_code,
               detected_text, description, status, likes_count, comments_count,
               report_count, report_reasons, cultural_context, created_at
               FROM letterings
               ORDER BY created_at DESC, id DESC
               LIMIT $1 OFFSET $2"#,
            safe_limit,
            safe_offset,
        )
        .fetch_all(&state.db)
        .await
        .map_err(AppError::internal)?;

        let total = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM letterings")
            .fetch_one(&state.db)
            .await
            .map_err(AppError::internal)?;

        (items, total)
    } else {
        let items = sqlx::query_as!(
            ModerationItem,
            r#"SELECT id, image_url, thumbnail_small, contributor_tag, pin_code,
               detected_text, description, status, likes_count, comments_count,
               report_count, report_reasons, cultural_context, created_at
               FROM letterings
               WHERE status = $1
               ORDER BY created_at ASC, id ASC
               LIMIT $2 OFFSET $3"#,
            status_filter,
            safe_limit,
            safe_offset,
        )
        .fetch_all(&state.db)
        .await
        .map_err(AppError::internal)?;

        let total =
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM letterings WHERE status = $1")
                .bind(status_filter)
                .fetch_one(&state.db)
                .await
                .map_err(AppError::internal)?;

        (items, total)
    };

    Ok(Json(ModerationQueueResponse { items, total }))
}

pub async fn approve_lettering(
    State(db): State<sqlx::PgPool>,
    Extension(claims): Extension<AdminClaims>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    apply_lettering_action(&db, id, &claims.sub, LetteringAction::Approve, "", false).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn reject_lettering(
    State(db): State<sqlx::PgPool>,
    Extension(claims): Extension<AdminClaims>,
    Path(id): Path<Uuid>,
    LimitedJson(body): LimitedJson<RejectRequest>,
) -> Result<StatusCode, AppError> {
    let reason = body.reason.as_deref().unwrap_or("Rejected by admin");
    apply_lettering_action(&db, id, &claims.sub, LetteringAction::Reject, reason, false).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_any_lettering(
    State(db): State<sqlx::PgPool>,
    Extension(claims): Extension<AdminClaims>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    apply_lettering_action(&db, id, &claims.sub, LetteringAction::Delete, "", false).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// "Keep & Clear": Resets report_count to 0, clears reasons, restores status to APPROVED
pub async fn clear_reports(
    State(db): State<sqlx::PgPool>,
    Extension(claims): Extension<AdminClaims>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    apply_lettering_action(&db, id, &claims.sub, LetteringAction::Keep, "", false).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn get_stats(State(state): State<AppState>) -> Result<Json<StatsResponse>, AppError> {
    // Single round-trip: aggregate all lettering stats in one pass, join city/like/comment counts.
    let row: (i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        r#"SELECT
            COUNT(*)                                              AS total_uploads,
            COUNT(*) FILTER (WHERE status = 'PENDING')           AS pending_approvals,
            COUNT(*) FILTER (WHERE status = 'APPROVED')          AS approved,
            COUNT(*) FILTER (WHERE status = 'REJECTED')          AS rejected,
            (SELECT COUNT(*)::bigint FROM cities)                 AS total_cities,
            (SELECT COUNT(*)::bigint FROM likes)                  AS total_likes,
            (SELECT COUNT(*)::bigint FROM comments)               AS total_comments
           FROM letterings"#,
    )
    .fetch_one(&state.db)
    .await
    .map_err(AppError::internal)?;

    Ok(Json(StatsResponse {
        total_uploads: row.0,
        pending_approvals: row.1,
        approved: row.2,
        rejected: row.3,
        total_cities: row.4,
        total_likes: row.5,
        total_comments: row.6,
    }))
}

pub async fn list_audit_logs(
    State(state): State<AppState>,
    Query(params): Query<AuditLogsQuery>,
) -> Result<Json<AdminAuditLogsResponse>, AppError> {
    let page = crate::presentation::http::pagination::Page::from_limits(
        params.limit,
        params.offset,
        &state.config.limits.pages.moderation,
        &state.config.limits.pagination,
    )?;

    let safe_limit = page.limit();
    let safe_offset = page.offset();
    let action = params
        .action
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_uppercase());
    let country_code = params
        .country_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_uppercase());

    let mut data_qb = QueryBuilder::<Postgres>::new(
        "SELECT id, admin_sub, action, lettering_id, metadata, created_at
         FROM admin_audit_logs
         WHERE 1=1",
    );
    if let Some(action) = &action {
        data_qb.push(" AND action = ").push_bind(action);
    }
    if let Some(lettering_id) = params.lettering_id {
        data_qb.push(" AND lettering_id = ").push_bind(lettering_id);
    }
    if let Some(country_code) = &country_code {
        data_qb
            .push(" AND UPPER(COALESCE(metadata->>'country_code', '')) = ")
            .push_bind(country_code);
    }
    data_qb
        .push(" ORDER BY created_at DESC, id DESC LIMIT ")
        .push_bind(safe_limit)
        .push(" OFFSET ")
        .push_bind(safe_offset);

    let items: Vec<AdminAuditLogItem> = data_qb
        .build_query_as()
        .fetch_all(&state.db)
        .await
        .map_err(AppError::internal)?;

    let mut count_qb =
        QueryBuilder::<Postgres>::new("SELECT COUNT(*)::bigint FROM admin_audit_logs WHERE 1=1");
    if let Some(action) = &action {
        count_qb.push(" AND action = ").push_bind(action);
    }
    if let Some(lettering_id) = params.lettering_id {
        count_qb
            .push(" AND lettering_id = ")
            .push_bind(lettering_id);
    }
    if let Some(country_code) = &country_code {
        count_qb
            .push(" AND UPPER(COALESCE(metadata->>'country_code', '')) = ")
            .push_bind(country_code);
    }
    let total: i64 = count_qb
        .build_query_scalar()
        .fetch_one(&state.db)
        .await
        .map_err(AppError::internal)?;

    Ok(Json(AdminAuditLogsResponse {
        items,
        total,
        limit: safe_limit,
        offset: safe_offset,
    }))
}

pub async fn bulk_lettering_action(
    State(db): State<sqlx::PgPool>,
    Extension(claims): Extension<AdminClaims>,
    LimitedJson(body): LimitedJson<BulkLetteringActionRequest>,
) -> Result<Json<BulkActionResponse>, AppError> {
    let action = match body.action.trim().to_lowercase().as_str() {
        "approve" => LetteringAction::Approve,
        "reject" => LetteringAction::Reject,
        "keep" => LetteringAction::Keep,
        "delete" => LetteringAction::Delete,
        _ => {
            return Err(AppError::BadRequest(
                "action must be one of approve, reject, delete, keep".into(),
            ));
        }
    };
    if body.ids.is_empty() {
        return Err(AppError::BadRequest("ids cannot be empty".into()));
    }
    if body.ids.len() > 200 {
        return Err(AppError::BadRequest(
            "bulk actions are limited to 200 items".into(),
        ));
    }
    let reason = body
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Bulk moderation action");
    let mut processed = 0;
    let mut failed_items = Vec::new();
    for id in body.ids.iter().copied() {
        match apply_lettering_action(&db, id, &claims.sub, action, reason, true).await {
            Ok(()) => processed += 1,
            Err(error) => failed_items.push(BulkActionFailure {
                id,
                error: AppError::from(error).user_message(),
            }),
        }
    }
    Ok(Json(BulkActionResponse {
        requested: body.ids.len(),
        processed,
        failed: failed_items.len(),
        failed_items,
    }))
}
