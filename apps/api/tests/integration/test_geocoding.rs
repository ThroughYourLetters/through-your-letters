use super::helpers::{expect_status, read_json, send, spawn_app};
use axum::{body::Body, http::Request, http::StatusCode};
use serde_json::Value;
use uuid::Uuid;

#[sqlx::test]
async fn saved_city_search_survives_provider_failure_and_discovery_reports_it(pool: sqlx::PgPool) {
    let app = spawn_app(&pool).await;
    app.stop_geocoder();
    let query = format!("GeocodingFixture{}", Uuid::now_v7().simple());
    let response = send(
        &app.app,
        Request::builder()
            .uri(format!("/api/v1/cities?q={query}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let response = expect_status(response, StatusCode::OK).await;
    assert!(read_json::<Vec<Value>>(response).await.is_empty());

    let response = send(
        &app.app,
        Request::builder()
            .uri(format!("/api/v1/cities/suggestions?q={query}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    expect_status(response, StatusCode::SERVICE_UNAVAILABLE).await;
}

#[sqlx::test]
async fn worldwide_search_persists_only_a_verified_selection(pool: sqlx::PgPool) {
    let app = super::helpers::spawn_app_with_geocoding_reply(&pool, vec![
        serde_json::json!({"name":"Fixture North","type":"city","lat":"13","lon":"76","address":{"country_code":"in"}}),
        serde_json::json!({"name":"Fixture South","type":"town","lat":"12","lon":"77","address":{"country_code":"in"}}),
    ], |_|{}).await;
    let get = |uri: &str| Request::builder().uri(uri).body(Body::empty()).unwrap();
    let saved = "/api/v1/cities?q=Fixture&discover=true";
    let choices: Vec<Value> = read_json(
        expect_status(
            send(&app.app, get("/api/v1/cities/suggestions?q=Fixture")).await,
            StatusCode::OK,
        )
        .await,
    )
    .await;
    assert_eq!(choices.len(), 2);
    assert!(choices[0].get("id").is_none());
    assert!(
        read_json::<Vec<Value>>(send(&app.app, get(saved)).await)
            .await
            .is_empty()
    );
    let select = |name: &str| {
        Request::builder()
            .method("POST")
            .uri("/api/v1/cities/select")
            .header("content-type", "application/json")
            .body(Body::from(
                serde_json::json!({"q":"Fixture","country_code":"IN","name":name}).to_string(),
            ))
            .unwrap()
    };
    expect_status(
        send(&app.app, select("Unlisted")).await,
        StatusCode::CONFLICT,
    )
    .await;
    let saved_city: Value = read_json(
        expect_status(
            send(&app.app, select("Fixture North")).await,
            StatusCode::OK,
        )
        .await,
    )
    .await;
    assert_eq!(saved_city["center_lat"], 13.0);
    assert!(saved_city.get("created_at").is_none());
    assert!(saved_city["cover_image_url"].is_null());
    assert_eq!(
        read_json::<Value>(send(&app.app, select("Fixture North")).await).await,
        saved_city
    );
    assert_eq!(
        read_json::<Vec<Value>>(send(&app.app, get(saved)).await).await,
        vec![saved_city]
    );
}
