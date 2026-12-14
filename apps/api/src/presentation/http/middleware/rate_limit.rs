use super::client_ip::ClientIp;
use crate::{
    limits::RateLimitPolicy,
    presentation::http::{errors::AppError, state::AppState},
};
use axum::{
    extract::{Extension, Request, State},
    middleware::Next,
    response::Response,
};

/// Apply the same fail-closed policy to every protected operation.
pub async fn enforce(
    state: &AppState,
    key: &str,
    policy: &RateLimitPolicy,
) -> Result<(), AppError> {
    let started = std::time::Instant::now();
    match state.rate_limiter.check(key, policy).await {
        Ok(None) => Ok(()),
        Ok(Some(retry_after_seconds)) => Err(AppError::RateLimited {
            retry_after_seconds: Some(retry_after_seconds),
        }),
        Err(error) => {
            state.metrics.limiter_failure(error.is_timeout());
            // Provider messages can contain request data; log only the failure category.
            tracing::error!(
                kind = ?error.kind(),
                timeout = error.is_timeout(),
                elapsed_ms = started.elapsed().as_millis(),
                "Abuse protection unavailable"
            );
            Err(AppError::ExternalService(anyhow::anyhow!(
                "Abuse protection unavailable"
            )))
        }
    }
}

pub async fn rate_limit_middleware(
    State(state): State<AppState>,
    Extension(ClientIp(ip)): Extension<ClientIp>,
    request: Request,
    next: Next,
) -> Result<Response, AppError> {
    let policy = RateLimitPolicy {
        requests: state.config.rate_limit_uploads_per_ip,
        window_seconds: 86400,
    };
    enforce(&state, &format!("upload:{ip}"), &policy).await?;
    Ok(next.run(request).await)
}
