use super::{
    handlers::{
        admin, admin_cities, admin_comments, admin_jobs, admin_locations, admin_region_policies,
        analytics, auth, cities, community, docs, gallery, geo, health, letterings, map_density,
        me, metrics, places, search, social, upload, ws,
    },
    middleware::admin::require_admin,
    middleware::rate_limit::rate_limit_middleware,
    middleware::request_id::request_id_middleware,
    state::AppState,
};
use axum::{
    Router,
    extract::DefaultBodyLimit,
    middleware,
    routing::{delete, get, patch, post, put},
};

pub fn create_router(state: AppState) -> Router {
    let admin_routes = Router::new()
        .route("/api/v1/admin/jobs/analysis", get(admin_jobs::analysis))
        .route(
            "/api/v1/admin/jobs/analysis/{id}/retry",
            post(admin_jobs::retry_analysis),
        )
        .route("/api/v1/admin/jobs/cleanup", get(admin_jobs::cleanup))
        .route(
            "/api/v1/admin/jobs/cleanup/{id}/retry",
            post(admin_jobs::retry_cleanup),
        )
        .route("/api/v1/admin/metrics", get(metrics::metrics))
        .route(
            "/api/v1/admin/location-repairs",
            get(admin_locations::report),
        )
        .route(
            "/api/v1/admin/location-repairs/{id}/preview",
            post(admin_locations::preview),
        )
        .route(
            "/api/v1/admin/location-repairs/{id}/apply",
            post(admin_locations::apply),
        )
        .route(
            "/api/v1/admin/location-repairs/{id}/history",
            get(admin_locations::history),
        )
        .route("/api/v1/admin/moderation", get(admin::get_moderation_queue))
        .route(
            "/api/v1/admin/letterings/{id}/approve",
            post(admin::approve_lettering),
        )
        .route(
            "/api/v1/admin/letterings/{id}/reject",
            post(admin::reject_lettering),
        )
        .route(
            "/api/v1/admin/letterings/{id}",
            delete(admin::delete_any_lettering),
        )
        .route(
            "/api/v1/admin/letterings/{id}/clear-reports",
            post(admin::clear_reports),
        )
        .route(
            "/api/v1/admin/letterings/bulk",
            post(admin::bulk_lettering_action),
        )
        .route(
            "/api/v1/admin/cities/discover",
            post(admin_cities::discover_cities),
        )
        .route(
            "/api/v1/admin/cities/bootstrap-capitals",
            post(admin_cities::bootstrap_capitals),
        )
        .route("/api/v1/admin/comments", get(admin_comments::list_comments))
        .route(
            "/api/v1/admin/comments/{id}/hide",
            post(admin_comments::hide_comment),
        )
        .route(
            "/api/v1/admin/comments/{id}/restore",
            post(admin_comments::restore_comment),
        )
        .route(
            "/api/v1/admin/comments/bulk",
            post(admin_comments::bulk_comment_action),
        )
        .route(
            "/api/v1/admin/comments/{id}",
            delete(admin_comments::delete_comment),
        )
        .route(
            "/api/v1/admin/region-policies",
            get(admin_region_policies::list_region_policies),
        )
        .route(
            "/api/v1/admin/region-policies/{country_code}",
            put(admin_region_policies::upsert_region_policy),
        )
        .route("/api/v1/admin/audit-logs", get(admin::list_audit_logs))
        .route("/api/v1/admin/stats", get(admin::get_stats))
        .route_layer(middleware::from_fn_with_state(state.clone(), require_admin));

    let upload_routes = Router::new()
        .route("/api/v1/letterings/upload", post(upload::upload_lettering))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            rate_limit_middleware,
        ))
        .layer(DefaultBodyLimit::max(
            state.config.limits.images.max_input_bytes
                + state.config.limits.images.max_fields
                    * state.config.limits.images.max_field_bytes
                + 65536,
        ))
        .route_layer(middleware::from_fn_with_state(
            state.images.clone(),
            super::middleware::upload_budget::upload_budget,
        ));

    let cached_public_routes = Router::new()
        .route("/api/v1/letterings", get(gallery::get_letterings))
        .route("/api/v1/geo/density", get(map_density::density))
        .route("/api/v1/geo/summary", get(map_density::summary))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            super::middleware::public_revision::require_public_revision,
        ));

    Router::new()
        // Health
        .route("/health", get(health::health_check))
        .route("/api/v1/places", get(places::search_places))
        // Letterings CRUD
        .route("/api/v1/letterings/search", get(search::search_letterings))
        .route(
            "/api/v1/letterings/{id}",
            get(letterings::get_lettering).delete(letterings::delete_lettering),
        )
        .route(
            "/api/v1/letterings/{id}/report",
            post(letterings::report_lettering),
        )
        .route(
            "/api/v1/letterings/{id}/download",
            get(letterings::download_lettering),
        )
        .route(
            "/api/v1/letterings/{id}/similar",
            get(letterings::get_similar),
        )
        // Contributors
        .route(
            "/api/v1/contributors/{tag}",
            get(letterings::get_contributor_letterings),
        )
        // Analytics
        .route(
            "/api/v1/analytics/neighborhoods",
            get(analytics::get_neighborhoods),
        )
        // Social
        .route("/api/v1/letterings/{id}/like", post(social::like_lettering))
        .route(
            "/api/v1/letterings/{id}/comments",
            post(social::add_comment).get(social::get_comments),
        )
        // Geo
        .route("/api/v1/geo/photos", get(map_density::photos))
        .route("/api/v1/geo/markers", get(geo::get_all_markers))
        .route("/api/v1/geo/nearby", get(geo::get_nearby_markers))
        .route("/api/v1/geo/coverage", get(geo::get_coverage))
        // Community
        .route(
            "/api/v1/community/leaderboard",
            get(community::get_leaderboard),
        )
        .route(
            "/api/v1/collections",
            get(community::list_collections).post(community::create_collection),
        )
        .route("/api/v1/collections/{id}", get(community::get_collection))
        .route(
            "/api/v1/collections/{collection_id}/items/{lettering_id}",
            post(community::add_to_collection).delete(community::remove_from_collection),
        )
        .route("/api/v1/challenges", get(community::list_challenges))
        // Cities
        .route("/api/v1/cities", get(cities::list_cities))
        .route(
            "/api/v1/cities/suggestions",
            get(cities::selection::suggestions),
        )
        .route("/api/v1/cities/select", post(cities::selection::select))
        .route("/api/v1/cities/{id}", get(cities::get_city))
        .route("/api/v1/cities/{id}/stats", get(cities::get_city_stats))
        // Docs
        .route("/api/v1/docs", get(docs::api_docs))
        // Auth
        .route("/api/v1/auth/register", post(auth::register))
        .route("/api/v1/auth/login", post(auth::login_user))
        .route("/api/v1/auth/me", get(auth::me))
        .route("/api/v1/auth/forgot-password", post(auth::forgot_password))
        .route("/api/v1/auth/reset-password", post(auth::reset_password))
        .route("/api/v1/auth/verify-email/{token}", get(auth::verify_email))
        // User workspace
        .route(
            "/api/v1/me/collections",
            get(community::list_my_collections),
        )
        .route("/api/v1/me/letterings", get(me::list_my_letterings))
        .route("/api/v1/me/letterings/{id}", patch(me::update_my_lettering))
        .route(
            "/api/v1/me/letterings/{id}/timeline",
            get(me::get_my_lettering_timeline),
        )
        .route("/api/v1/me/notifications", get(me::list_notifications))
        .route(
            "/api/v1/me/notifications/{id}/read",
            post(me::mark_notification_read),
        )
        .route("/api/v1/me/account", delete(me::delete_account))
        // Revisits
        .route(
            "/api/v1/letterings/{id}/revisits",
            get(letterings::get_revisits).post(letterings::link_revisit),
        )
        // WebSocket live feed
        .route("/ws/feed", get(ws::ws_handler))
        // Admin login (unprotected)
        .route("/api/v1/admin/login", post(admin::login))
        // Admin (protected by JWT middleware)
        .merge(upload_routes)
        .merge(cached_public_routes)
        .merge(admin_routes)
        .layer(middleware::from_fn_with_state(
            super::middleware::cache_policy::PublicChanges {
                cache: state.cache.clone(),
                feed: state.ws_broadcaster.clone(),
            },
            super::middleware::cache_policy::cache_policy,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            super::middleware::user::validate_session,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            super::middleware::client_ip::resolve_client_ip,
        ))
        .layer(middleware::from_fn_with_state(
            state.metrics.clone(),
            super::middleware::logging::logging_middleware,
        ))
        .layer(middleware::from_fn(request_id_middleware))
        .layer(DefaultBodyLimit::max(
            state.config.limits.http.json_max_bytes,
        ))
        .with_state(state)
}
