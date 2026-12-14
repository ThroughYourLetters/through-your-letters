//! A worldwide search changes no city records. Import validates the selection
//! against the provider cache and never overwrites an administrator's changes.
use super::{City, city_name_from_place, is_city_like};
use crate::presentation::http::{
    bounded_json::LimitedJson,
    errors::AppError,
    middleware::{client_ip::ClientIp, rate_limit::enforce},
    state::AppState,
};
use axum::{
    Extension, Json,
    extract::{Query, State},
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct Search {
    q: String,
}

#[derive(Serialize, TS)]
pub struct CitySuggestion {
    name: String,
    country_code: String,
    center_lat: f64,
    center_lng: f64,
}

#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct CitySelection {
    q: String,
    name: String,
    country_code: String,
}

async fn candidates(
    state: &AppState,
    ip: std::net::IpAddr,
    query: &str,
) -> Result<Vec<CitySuggestion>, AppError> {
    let q = query.trim();
    if !(2..=200).contains(&q.chars().count()) {
        return Err(AppError::BadRequest(
            "Enter a city name of 2 to 200 characters".into(),
        ));
    }
    enforce(
        state,
        &format!("place-search:{ip}"),
        &state.config.limits.security.place_search,
    )
    .await?;
    let limit = state.config.limits.pages.city_discovery.max_limit.min(30);
    let places = state
        .geocoder
        .cities(q, None, limit)
        .await
        .map_err(super::super::places::search_error)?;
    let mut cities = Vec::new();
    for place in places.into_iter().filter(is_city_like).take(limit as usize) {
        let name = city_name_from_place(&place);
        let Some(code) = place
            .address
            .as_ref()
            .and_then(|a| a.country_code.as_deref())
        else {
            continue;
        };
        if name.eq_ignore_ascii_case("unknown")
            || name.chars().count() > 255
            || code.len() != 2
            || !code.bytes().all(|b| b.is_ascii_alphabetic())
        {
            continue;
        }
        let Ok(point) = place.coordinates() else {
            continue;
        };
        let country_code = code.to_ascii_uppercase();
        if cities
            .iter()
            .any(|city: &CitySuggestion| city.name == name && city.country_code == country_code)
        {
            continue;
        }
        cities.push(CitySuggestion {
            name,
            country_code,
            center_lat: point.coordinates[1],
            center_lng: point.coordinates[0],
        });
    }
    Ok(cities)
}

pub async fn suggestions(
    State(state): State<AppState>,
    Extension(ClientIp(ip)): Extension<ClientIp>,
    Query(search): Query<Search>,
) -> Result<Json<Vec<CitySuggestion>>, AppError> {
    Ok(Json(candidates(&state, ip, &search.q).await?))
}

pub async fn select(
    State(state): State<AppState>,
    Extension(ClientIp(ip)): Extension<ClientIp>,
    LimitedJson(selection): LimitedJson<CitySelection>,
) -> Result<Json<City>, AppError> {
    let city = candidates(&state, ip, &selection.q)
        .await?
        .into_iter()
        .find(|c| c.name == selection.name && c.country_code == selection.country_code)
        .ok_or_else(|| AppError::Conflict("City suggestion expired. Search again.".into()))?;
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "INSERT INTO cities(id,name,country_code,center_lat,center_lng,default_zoom,is_active)
        VALUES ($1,$2,$3,$4,$5,12,true) ON CONFLICT (name,country_code) DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .bind(&city.name)
    .bind(&city.country_code)
    .bind(city.center_lat)
    .bind(city.center_lng)
    .execute(&mut *tx)
    .await?;
    let saved = sqlx::query_as::<_,City>("SELECT id,name,country_code,center_lat,center_lng,default_zoom,description,cover_image_url,is_active
        FROM cities WHERE name=$1 AND country_code=$2 AND is_active")
        .bind(city.name).bind(city.country_code).fetch_optional(&mut *tx).await?
        .ok_or_else(||AppError::Conflict("This city is unavailable".into()))?;
    tx.commit().await?;
    Ok(Json(saved))
}
