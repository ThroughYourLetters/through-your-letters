use crate::domain::social::moderation::assess_comment;
use crate::domain::social::repository::SocialRepository;
use crate::presentation::http::bounded_json::LimitedJson;
use crate::presentation::http::pagination::{
    CursorQuery, Page, TimePosition, continuation, decode_cursor, next_link,
};
use crate::presentation::http::{
    contracts::PublicComment,
    errors::AppError,
    middleware::{
        client_ip::ClientIp,
        rate_limit::enforce,
        user::{Account, Viewer},
    },
    state::AppState,
};
use axum::{
    Json,
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
};
use serde::Deserialize;

use uuid::Uuid;

#[derive(Deserialize)]
pub struct AddCommentRequest {
    pub content: String,
}

pub async fn like_lettering(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Extension(ClientIp(ip)): Extension<ClientIp>,
    Viewer(user_id): Viewer,
) -> Result<Json<serde_json::Value>, AppError> {
    let ip = ip.to_string();

    // Use user_id for authenticated requests so likes are per-account, not per-IP.
    // Anonymous users still get IP-based deduplication as before.

    let (liked, count) = state.social_repo.toggle_like(id, user_id, &ip).await?;
    state.cache.invalidate().await;

    Ok(Json(
        serde_json::json!({ "liked": liked, "likes_count": count }),
    ))
}

pub async fn add_comment(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Extension(ClientIp(ip)): Extension<ClientIp>,
    account: Account,
    LimitedJson(body): LimitedJson<AddCommentRequest>,
) -> Result<Json<PublicComment>, AppError> {
    let user_id = account.id;

    let content = body.content.as_str();

    if content.trim().is_empty() {
        return Err(AppError::BadRequest("Comment cannot be empty".into()));
    }
    if content.len() > 500 {
        return Err(AppError::BadRequest(
            "Comment must be 500 characters or less".into(),
        ));
    }

    let region_policy = sqlx::query_as::<_, (bool, String)>(
        "SELECT COALESCE(rp.comments_enabled, true) AS comments_enabled,
                COALESCE(rp.auto_moderation_level, 'standard') AS auto_moderation_level
         FROM readable_letterings($2) l
         JOIN cities c ON c.id = l.city_id
         LEFT JOIN region_policies rp ON rp.country_code = c.country_code
         WHERE l.id = $1",
    )
    .bind(id)
    .bind(user_id)
    .fetch_optional(&state.db)
    .await
    .map_err(AppError::internal)?
    .ok_or_else(|| AppError::NotFound("Lettering not found".to_string()))?;

    if !region_policy.0 {
        return Err(AppError::Forbidden(
            "Comments are disabled for this region".to_string(),
        ));
    }

    let ip = ip.to_string();
    enforce(
        &state,
        &format!("comment:{id}:{user_id}"),
        &state.config.limits.security.comment,
    )
    .await?;

    let comment = state
        .social_repo
        .add_comment(id, user_id, content.to_string(), Some(&ip), {
            let assessment = assess_comment(content, &region_policy.1);
            crate::domain::social::comment::CommentModerationInput {
                status: assessment.status,
                moderation_score: assessment.moderation_score,
                moderation_flags: assessment.moderation_flags,
                auto_flagged: assessment.auto_flagged,
                needs_review: assessment.needs_review,
                review_priority: assessment.review_priority,
                moderated_by: assessment.moderated_by,
                moderation_reason: assessment.moderation_reason,
            }
        })
        .await?;
    state.cache.invalidate().await;

    Ok(Json(comment.into()))
}

pub async fn get_comments(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Query(query): Query<CursorQuery>,
    Viewer(requester): Viewer,
) -> Result<(HeaderMap, Json<Vec<PublicComment>>), AppError> {
    let page = Page::from_limits(
        query.limit,
        0,
        &state.config.limits.pages.activity,
        &state.config.limits.pagination,
    )?;
    let limit = page.limit();
    let scope = format!("comments:{id}");
    let after: Option<TimePosition> = decode_cursor(
        query.after.as_deref(),
        &scope,
        &state.config.limits.pagination,
    )?;
    let mut comments = state
        .social_repo
        .get_readable_comments(
            id,
            requester,
            limit + 1,
            after.map(|position| (position.created_at, position.id)),
        )
        .await
        .map_err(AppError::internal)?;
    let next = continuation(&mut comments, page, &scope, |row| TimePosition {
        created_at: row.created_at,
        id: row.id,
    })?;
    let headers = next_link(
        &format!("/api/v1/letterings/{id}/comments"),
        &[("limit", limit.to_string())],
        next.as_deref(),
    )?;
    Ok((
        headers,
        Json(comments.into_iter().map(Into::into).collect()),
    ))
}
