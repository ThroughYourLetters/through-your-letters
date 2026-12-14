use axum::{http::header, response::IntoResponse};

pub async fn api_docs() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/json")],
        include_str!("openapi.json"),
    )
}
