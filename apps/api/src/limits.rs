use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::num::{NonZeroU32, NonZeroUsize};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub database: DatabaseLimits,
    pub http: HttpLimits,
    pub auth: AuthLimits,
    pub workers: WorkerLimits,
    pub redis_budget: RedisBudget,
    pub cache: CacheLimits,
    pub queue: QueueLimits,
    pub gallery: PageLimits,
    pub pages: ListLimits,
    pub pagination: PaginationLimits,
    pub map: MapLimits,
    pub location_repairs: LocationRepairLimits,
    pub geocoding: GeocodingLimits,
    pub city_services: CityServiceLimits,
    pub summaries: SummaryLimits,
    pub email: EmailLimits,
    pub security: SecurityLimits,
    pub passwords: PasswordLimits,
    pub images: ImageLimits,
    pub storage: StorageLimits,
    pub shutdown: ShutdownLimits,
    pub ocr: OcrLimits,
    pub uploads_per_ip_per_day: u32,
    pub web: WebLimits,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatabaseLimits {
    pub max_connections: NonZeroU32,
    pub acquire_timeout_ms: NonZeroU32,
    pub statement_timeout_ms: NonZeroU32,
    pub lock_timeout_ms: NonZeroU32,
    pub idle_transaction_timeout_ms: NonZeroU32,
    pub migration_timeout_ms: NonZeroU32,
}

impl DatabaseLimits {
    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(
            self.max_connections.get() <= 256,
            "database.max_connections must be 1..256"
        );
        ensure!(
            (100..=30000).contains(&self.acquire_timeout_ms.get()),
            "database.acquire_timeout_ms must be 100..30000"
        );
        ensure!(
            (100..=60000).contains(&self.statement_timeout_ms.get()),
            "database.statement_timeout_ms must be 100..60000"
        );
        ensure!(
            self.lock_timeout_ms <= self.statement_timeout_ms,
            "database.lock_timeout_ms must not exceed statement_timeout_ms"
        );
        ensure!(
            (1000..=300000).contains(&self.idle_transaction_timeout_ms.get()),
            "database.idle_transaction_timeout_ms must be 1000..300000"
        );
        ensure!(
            self.migration_timeout_ms >= self.statement_timeout_ms
                && self.migration_timeout_ms.get() <= 900000,
            "database.migration_timeout_ms must cover the query deadline and be at most 900000"
        );
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HttpLimits {
    pub json_max_bytes: usize,
    pub bounded_json_max_bytes: usize,
    pub body_read_timeout_ms: u32,
    pub cors_max_age_seconds: u32,
    pub websocket_buffer: NonZeroUsize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthLimits {
    pub user_token_seconds: u32,
    pub admin_token_seconds: u32,
    pub verification_token_seconds: u32,
    pub reset_token_seconds: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerLimits {
    pub approval_delay_minutes: i64,
    pub approval_poll_seconds: u64,
    pub approval_batch_size: i64,
    pub analytics_poll_seconds: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PasswordLimits {
    pub workers: NonZeroUsize,
    pub work_timeout_ms: u64,
    pub max_verify_bytes: usize,
    pub max_verify_cost: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageLimits {
    pub workers: NonZeroUsize,
    pub concurrent_uploads: NonZeroUsize,
    pub max_input_bytes: usize,
    pub max_pixels: u64,
    pub max_dimension: u32,
    pub max_decoded_bytes: u64,
    pub work_timeout_ms: u64,
    pub upload_timeout_ms: u64,
    pub scan_timeout_ms: u64,
    pub max_field_bytes: usize,
    pub max_fields: usize,
    pub max_provider_response_bytes: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorageLimits {
    pub upload_lease_seconds: u64,
    pub orphan_scan_seconds: u64,
    pub orphan_batch_size: u32,
    pub orphan_retry_initial_seconds: u64,
    pub orphan_retry_max_seconds: u64,
    pub cleanup_poll_seconds: u64,
    pub cleanup_lease_seconds: u64,
    pub cleanup_request_timeout_seconds: u64,
    pub retry_initial_seconds: u64,
    pub retry_max_seconds: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShutdownLimits {
    pub grace_seconds: u64,
    pub release_margin_seconds: u64,
    pub runtime_timeout_ms: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OcrLimits {
    pub endpoint: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RedisBudget {
    pub monthly_commands: u64,
    pub reserved_commands: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CacheLimits {
    pub ttl_seconds: u64,
    pub freshness_timeout_ms: u64,
    pub cleanup_interval_seconds: u64,
    pub maintenance_timeout_ms: u64,
    pub cleanup_batch_size: NonZeroU32,
    pub max_entries: usize,
    pub max_bytes: usize,
    pub max_value_bytes: usize,
    pub fetch_lanes: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueueLimits {
    pub poll_seconds: u64,
    pub lease_seconds: u64,
    pub job_timeout_seconds: u64,
    pub recovery_seconds: u64,
    pub recovery_batch_size: u32,
    pub retry_initial_seconds: u64,
    pub retry_max_seconds: u64,
    pub job_max_attempts: u32,
    pub http_timeout_seconds: u64,
}

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct PageLimits {
    pub default_limit: i64,
    pub max_limit: i64,
}

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct ListLimits {
    pub places: PageLimits,
    pub city_discovery: PageLimits,
    pub capitals: PageLimits,
    pub owner: PageLimits,
    pub search: PageLimits,
    pub discovery: PageLimits,
    pub collection_items: PageLimits,
    pub moderation: PageLimits,
    pub cities: PageLimits,
    pub regions: PageLimits,
    pub activity: PageLimits,
    pub events: PageLimits,
    pub jobs: PageLimits,
    pub markers: PageLimits,
    pub coverage: PageLimits,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaginationLimits {
    pub max_offset: i64,
    pub max_cursor_bytes: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocationRepairLimits {
    pub max_evidence_bytes: usize,
}

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct MapLimits {
    pub nearby_page_size: u32,
    pub nearby_max_limit: u32,
    pub max_nearby_radius_m: u32,
    pub max_cells: u32,
    pub grid_pixels: u32,
    pub query_timeout_ms: u32,
    pub move_debounce_ms: u32,
    pub query_gc_seconds: u32,
    pub heat_radius_pixels: u32,
    pub heat_blur_pixels: u32,
    pub heat_saturation_count: u32,
    pub detail_zoom: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GeocodingLimits {
    pub search_url: String,
    pub request_timeout_ms: u32,
    pub total_timeout_ms: u32,
    pub min_interval_ms: u32,
    pub failure_cooldown_seconds: u32,
    pub positive_ttl_seconds: u32,
    pub negative_ttl_seconds: u32,
    pub max_entries: u32,
    pub max_response_bytes: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CityServiceLimits {
    pub wikipedia_url: String,
    pub capitals_url: String,
    pub request_timeout_ms: u32,
    pub total_timeout_ms: u32,
    pub max_response_bytes: usize,
    pub max_enrichments: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SummaryLimits {
    pub leaderboard: i64,
    pub neighborhoods: i64,
    pub city_neighborhoods: i64,
    pub related_photos: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmailLimits {
    pub request_timeout_ms: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RateLimitPolicy {
    pub requests: u32,
    pub window_seconds: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecurityLimits {
    pub redis_connect_timeout_ms: u32,
    pub redis_response_timeout_ms: u32,
    pub max_forwarded_hops: usize,
    pub register: RateLimitPolicy,
    pub login: RateLimitPolicy,
    pub forgot_password: RateLimitPolicy,
    pub reset_password: RateLimitPolicy,
    pub admin_login: RateLimitPolicy,
    pub place_search: RateLimitPolicy,
    pub comment: RateLimitPolicy,
    pub report: RateLimitPolicy,
}

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct WebLimits {
    pub request_timeout_ms: u32,
    pub search_debounce_ms: u32,
    pub city_search_debounce_ms: u32,
    pub saved_upload_refresh_ms: u32,
    pub offline_max_entries: u32,
    pub offline_max_bytes: u64,
    pub offline_page_size: u32,
    pub offline_retry_delay_seconds: u32,
    pub offline_lease_margin_ms: u32,
    pub geolocation_timeout_seconds: u32,
    pub dev_port: u16,
    pub live_dev_port: u16,
    pub gallery_page_size: i64,
    pub query_stale_seconds: u64,
    pub query_retries: u32,
    pub image_cache_entries: usize,
    pub image_cache_seconds: u64,
}

impl Limits {
    /// Hash only values shared with the browser, in canonical key order.
    pub fn public_digest(&self) -> String {
        use sha2::{Digest, Sha256};
        let mut public = serde_json::json!({
            "web": self.web, "pages": self.pages, "map": self.map, "gallery": self.gallery,
            "images": {"max_input_bytes":self.images.max_input_bytes, "upload_timeout_ms":self.images.upload_timeout_ms}
        });
        public.sort_all_objects();
        format!("{:x}", Sha256::digest(public.to_string()))
    }

    pub fn load() -> Result<Self> {
        Self::load_with_overrides(|_| Ok(()))
    }

    pub(crate) fn load_with_overrides(apply: impl FnOnce(&mut Self) -> Result<()>) -> Result<Self> {
        match std::env::var_os("TTL_LIMITS_FILE") {
            Some(path) => {
                let text = std::fs::read_to_string(path).context("read TTL_LIMITS_FILE")?;
                Self::parse_with_overrides(&text, apply)
            }
            None => Self::parse_with_overrides(include_str!("../config/runtime.json"), apply),
        }
    }

    pub fn bundled() -> Result<Self> {
        Self::parse(include_str!("../config/runtime.json"))
    }

    pub fn parse(text: &str) -> Result<Self> {
        Self::parse_with_overrides(text, |_| Ok(()))
    }

    fn parse_with_overrides(
        text: &str,
        apply: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<Self> {
        let mut limits: Self = serde_json::from_str(text).context("parse runtime limits")?;
        apply(&mut limits)?;
        limits.validate()?;
        Ok(limits)
    }

    pub(crate) fn validate(&self) -> Result<()> {
        let database = &self.database;
        database.validate()?;
        ensure!(
            self.map.query_timeout_ms <= database.statement_timeout_ms.get(),
            "map query timeout exceeds the database query budget"
        );
        let http = &self.http;
        ensure!(
            (1024..=2_097_152).contains(&http.json_max_bytes)
                && (1024..=65536).contains(&http.bounded_json_max_bytes)
                && http.bounded_json_max_bytes <= http.json_max_bytes
                && (100..=30000).contains(&http.body_read_timeout_ms)
                && http.cors_max_age_seconds <= 86400
                && http.websocket_buffer.get() <= 10000,
            "invalid JSON body, body deadline, CORS, or WebSocket buffer budgets"
        );
        let auth = &self.auth;
        ensure!(
            (60..=31_536_000).contains(&auth.user_token_seconds)
                && (60..=604800).contains(&auth.admin_token_seconds)
                && (60..=604800).contains(&auth.verification_token_seconds)
                && (60..=86400).contains(&auth.reset_token_seconds),
            "invalid user, admin, verification, or recovery token lifetimes"
        );
        let workers = &self.workers;
        ensure!(
            (1..=10080).contains(&workers.approval_delay_minutes)
                && (1..=86400).contains(&workers.approval_poll_seconds)
                && (1..=1000).contains(&workers.approval_batch_size)
                && (60..=86400).contains(&workers.analytics_poll_seconds),
            "invalid approval or analytics worker budgets"
        );
        ensure!(
            self.cache.cleanup_batch_size.get() <= 10000,
            "cache cleanup batch must be 1..10000 rows"
        );
        ensure!(
            (30..=3600).contains(&self.cache.cleanup_interval_seconds)
                && (100..=5000).contains(&self.cache.maintenance_timeout_ms),
            "invalid cache maintenance interval or timeout"
        );
        ensure!(
            (100..=5000).contains(&self.cache.freshness_timeout_ms),
            "cache freshness check must be 100..5000 milliseconds"
        );
        if let Some(endpoint) = &self.ocr.endpoint {
            let ocr = reqwest::Url::parse(endpoint).context("invalid OCR endpoint")?;
            ensure!(
                ocr.scheme() == "https"
                    && ocr.host_str().is_some()
                    && ocr.username().is_empty()
                    && ocr.password().is_none()
                    && ocr.query().is_none()
                    && ocr.fragment().is_none(),
                "OCR endpoint must use HTTPS without credentials, query, or fragment"
            );
        }
        ensure!(
            (2..=25).contains(&self.shutdown.grace_seconds)
                && self.shutdown.release_margin_seconds > 0
                && self.shutdown.release_margin_seconds < self.shutdown.grace_seconds
                && (100..=3000).contains(&self.shutdown.runtime_timeout_ms),
            "shutdown requires 2..25 seconds, a smaller positive release margin, and 100..3000 milliseconds for runtime teardown"
        );
        let storage = &self.storage;
        ensure!(
            (10..=3600).contains(&storage.upload_lease_seconds)
                && storage.upload_lease_seconds.saturating_mul(1000)
                    >= self.images.upload_timeout_ms.saturating_add(5000)
                && (30..=3600).contains(&storage.orphan_scan_seconds)
                && (1..=1000).contains(&storage.orphan_batch_size)
                && storage.orphan_retry_initial_seconds >= storage.orphan_scan_seconds
                && storage.orphan_retry_max_seconds >= storage.orphan_retry_initial_seconds
                && storage.orphan_retry_max_seconds <= 31_536_000,
            "upload leases must outlive request deadlines, and orphan recovery requires bounded scans and retries"
        );
        ensure!(
            (1..=60).contains(&storage.cleanup_poll_seconds)
                && (10..=3600).contains(&storage.cleanup_lease_seconds)
                && storage.cleanup_request_timeout_seconds > 0
                && storage.cleanup_request_timeout_seconds.saturating_add(5)
                    <= storage.cleanup_lease_seconds
                && storage.retry_initial_seconds > 0
                && storage.retry_max_seconds >= storage.retry_initial_seconds
                && storage.retry_max_seconds <= 86400,
            "invalid storage cleanup polling, lease, timeout, or retry bounds"
        );
        let images = &self.images;
        ensure!(
            images.workers.get() <= 4
                && images.concurrent_uploads.get() <= 8
                && (1024..=33_554_432).contains(&images.max_input_bytes)
                && (1..=64_000_000).contains(&images.max_pixels)
                && (1..=32768).contains(&images.max_dimension)
                && (1024..=268_435_456).contains(&images.max_decoded_bytes),
            "invalid image concurrency, compressed bytes, dimensions, pixels, or decoded byte limits"
        );
        ensure!(
            (100..=120000).contains(&images.work_timeout_ms)
                && images.upload_timeout_ms >= images.work_timeout_ms
                && images.upload_timeout_ms <= 180000
                && (100..=30000).contains(&images.scan_timeout_ms)
                && images.scan_timeout_ms <= images.upload_timeout_ms
                && (64..=65536).contains(&images.max_field_bytes)
                && (5..=32).contains(&images.max_fields)
                && (1024..=1_048_576).contains(&images.max_provider_response_bytes),
            "invalid image deadlines, multipart fields, or provider response limit"
        );
        let passwords = &self.passwords;
        ensure!(
            passwords.workers.get() <= 8
                && (100..=30000).contains(&passwords.work_timeout_ms)
                && (72..=4096).contains(&passwords.max_verify_bytes)
                && (bcrypt::DEFAULT_COST..=16).contains(&passwords.max_verify_cost),
            "password limits require 1..8 workers, 100..30000 milliseconds, 72..4096 verification bytes, and bcrypt cost 12..16"
        );
        let security = &self.security;
        ensure!(
            (100..=30000).contains(&security.redis_connect_timeout_ms)
                && (100..=30000).contains(&security.redis_response_timeout_ms),
            "security Redis timeouts must be 100..30000 milliseconds"
        );
        ensure!(
            (1..=64).contains(&security.max_forwarded_hops),
            "security.max_forwarded_hops must be 1..64"
        );
        for policy in [
            &security.register,
            &security.login,
            &security.forgot_password,
            &security.reset_password,
            &security.admin_login,
            &security.place_search,
            &security.comment,
            &security.report,
        ] {
            ensure!(
                (1..=1_000_000).contains(&policy.requests)
                    && (1..=604800).contains(&policy.window_seconds),
                "security rate limits require 1..1000000 requests and 1..604800 seconds"
            );
        }
        ensure!(
            self.uploads_per_ip_per_day > 0,
            "upload rate limit must be positive"
        );
        ensure!(
            (100..=30000).contains(&self.email.request_timeout_ms),
            "email request timeout must be 100..30000 milliseconds"
        );
        ensure!(
            (1000..=120000).contains(&self.web.request_timeout_ms)
                && self.web.request_timeout_ms
                    >= self.city_services.total_timeout_ms.saturating_add(1000)
                && (100..=2000).contains(&self.web.search_debounce_ms)
                && (100..=2000).contains(&self.web.city_search_debounce_ms)
                && (500..=60000).contains(&self.web.saved_upload_refresh_ms),
            "invalid browser request, search debounce, or saved-upload refresh budgets"
        );
        let cities = &self.city_services;
        ensure!(
            (100..=30000).contains(&cities.request_timeout_ms)
                && cities.total_timeout_ms >= cities.request_timeout_ms
                && cities.total_timeout_ms > self.geocoding.total_timeout_ms
                && cities.total_timeout_ms <= 60000
                && (1024..=4_194_304).contains(&cities.max_response_bytes)
                && cities.max_enrichments <= 20,
            "invalid city service request, total, response byte, or enrichment budget"
        );
        for (name, address) in [
            ("wikipedia_url", &cities.wikipedia_url),
            ("capitals_url", &cities.capitals_url),
        ] {
            let url = reqwest::Url::parse(address)
                .with_context(|| format!("parse city_services.{name}"))?;
            ensure!(
                url.scheme() == "https"
                    && url.host_str().is_some()
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.query().is_none()
                    && url.fragment().is_none(),
                "city_services.{name} must be HTTPS without credentials, query, or fragment"
            );
        }
        for (name, limit, ceiling) in [
            ("leaderboard", self.summaries.leaderboard, 1000),
            ("neighborhoods", self.summaries.neighborhoods, 5000),
            (
                "city_neighborhoods",
                self.summaries.city_neighborhoods,
                5000,
            ),
            ("related_photos", self.summaries.related_photos, 50),
        ] {
            ensure!(
                (1..=ceiling).contains(&limit),
                "summaries.{name} must be 1..{ceiling}"
            );
        }
        let geo = &self.geocoding;
        let url = reqwest::Url::parse(&geo.search_url).context("parse geocoding search URL")?;
        ensure!(
            url.scheme() == "https"
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none(),
            "geocoding.search_url must be HTTPS without credentials, query, or fragment"
        );
        ensure!(
            (100..=30000).contains(&geo.request_timeout_ms)
                && geo.total_timeout_ms > geo.request_timeout_ms
                && geo.total_timeout_ms <= 60000,
            "invalid geocoding timeout bounds"
        );
        ensure!(
            (1000..=60000).contains(&geo.min_interval_ms),
            "geocoding interval must be 1000..60000 milliseconds"
        );
        ensure!(
            (1..=86400).contains(&geo.failure_cooldown_seconds),
            "geocoding failure cooldown must be 1..86400 seconds"
        );
        ensure!(
            (1..=31536000).contains(&geo.positive_ttl_seconds)
                && (1..=86400).contains(&geo.negative_ttl_seconds),
            "invalid geocoding cache TTL"
        );
        ensure!(
            (1..=100000).contains(&geo.max_entries)
                && (1024..=1048576).contains(&geo.max_response_bytes),
            "invalid geocoding cache capacity"
        );
        ensure!(
            (2..=1_000_000).contains(&self.map.heat_saturation_count),
            "heat saturation must be 2..1000000 uploads"
        );
        ensure!(
            (32..=4096).contains(&self.map.max_cells),
            "map.max_cells must be 32..4096"
        );
        ensure!(
            self.map.grid_pixels.is_power_of_two() && (8..=256).contains(&self.map.grid_pixels),
            "map.grid_pixels must be a power of two from 8..256"
        );
        ensure!(
            (100..=30000).contains(&self.map.query_timeout_ms),
            "map query timeout must be 100..30000 milliseconds"
        );
        ensure!(
            (100..=2000).contains(&self.map.move_debounce_ms),
            "map debounce must be 100..2000 milliseconds"
        );
        ensure!(
            (1..=60).contains(&self.map.query_gc_seconds),
            "map query retention must be 1..60 seconds"
        );
        ensure!(
            (8..=128).contains(&self.map.heat_radius_pixels)
                && (1..=128).contains(&self.map.heat_blur_pixels),
            "invalid heatmap radius or blur"
        );
        ensure!(
            (10..=20).contains(&self.map.detail_zoom),
            "map detail zoom must be 10..20"
        );
        ensure!(
            (1..=20000).contains(&self.map.nearby_max_limit)
                && self.map.nearby_page_size > 0
                && self.map.nearby_page_size <= self.map.nearby_max_limit
                && (1..=20_100_000).contains(&self.map.max_nearby_radius_m),
            "invalid nearby result, page, or radius limits"
        );
        ensure!(
            (64..=65536).contains(&self.location_repairs.max_evidence_bytes),
            "location repair evidence must be 64..65536 bytes"
        );
        ensure!(
            (1..=60).contains(&self.web.geolocation_timeout_seconds),
            "geolocation timeout must be 1..60 seconds"
        );
        ensure!(
            (1..=1000).contains(&self.web.offline_max_entries)
                && self.web.offline_page_size > 0
                && self.web.offline_page_size <= self.web.offline_max_entries
                && self.web.offline_max_bytes >= self.images.max_input_bytes as u64
                && self.web.offline_max_bytes <= 1_073_741_824
                && (1..=3600).contains(&self.web.offline_retry_delay_seconds)
                && (1000..=60_000).contains(&self.web.offline_lease_margin_ms),
            "invalid saved-upload count, byte, page, retry, or lease limits"
        );
        ensure!(
            self.web.dev_port > 0
                && self.web.live_dev_port > 0
                && self.web.dev_port != self.web.live_dev_port,
            "local and live ports must be nonzero and distinct"
        );
        ensure!(
            self.cache.fetch_lanes <= self.cache.max_entries,
            "fetch lanes exceed entry capacity"
        );
        ensure!(
            std::time::Instant::now()
                .checked_add(std::time::Duration::from_secs(self.cache.ttl_seconds))
                .is_some(),
            "cache TTL exceeds clock range"
        );
        ensure!(
            self.cache.fetch_lanes > 0,
            "cache.fetch_lanes must be positive"
        );
        ensure!(
            self.cache.max_entries > 0
                && self.cache.max_bytes > 0
                && self.cache.max_value_bytes > 0,
            "cache capacities must be positive"
        );
        ensure!(
            self.cache.max_value_bytes <= self.cache.max_bytes,
            "cache value limit exceeds capacity"
        );
        ensure!(
            (1..=60).contains(&self.queue.poll_seconds)
                && (30..=3600).contains(&self.queue.recovery_seconds)
                && (1..=1000).contains(&self.queue.recovery_batch_size),
            "invalid job polling or recovery limits"
        );
        ensure!(
            (10..=3600).contains(&self.queue.lease_seconds)
                && self.queue.job_timeout_seconds > 0
                && self.queue.job_timeout_seconds.saturating_add(5) <= self.queue.lease_seconds,
            "job timeout must leave at least five seconds within its lease"
        );
        ensure!(
            self.queue.retry_initial_seconds > 0
                && self.queue.retry_max_seconds >= self.queue.retry_initial_seconds
                && self.queue.retry_max_seconds <= 86400,
            "queue retry bounds are invalid"
        );
        ensure!(
            (1..=100).contains(&self.queue.job_max_attempts)
                && self.queue.http_timeout_seconds > 0
                && self.queue.http_timeout_seconds <= self.queue.job_timeout_seconds,
            "invalid job attempts or HTTP timeout"
        );
        ensure!(
            self.gallery.default_limit > 0
                && self.gallery.max_limit >= self.gallery.default_limit
                && self.gallery.max_limit <= 1000,
            "gallery limits are invalid"
        );
        for (name, page, ceiling) in [
            ("places", &self.pages.places, 10),
            ("city_discovery", &self.pages.city_discovery, 50),
            ("capitals", &self.pages.capitals, 500),
            ("owner", &self.pages.owner, 100),
            ("search", &self.pages.search, 100),
            ("discovery", &self.pages.discovery, 100),
            ("collection_items", &self.pages.collection_items, 200),
            ("moderation", &self.pages.moderation, 200),
            ("cities", &self.pages.cities, 500),
            ("regions", &self.pages.regions, 500),
            ("activity", &self.pages.activity, 100),
            ("events", &self.pages.events, 100),
            ("jobs", &self.pages.jobs, 100),
            ("markers", &self.pages.markers, 10000),
            ("coverage", &self.pages.coverage, 20000),
        ] {
            ensure!(
                page.default_limit > 0
                    && page.default_limit <= page.max_limit
                    && page.max_limit <= ceiling,
                "pages.{name} must have 1 <= default_limit <= max_limit <= {ceiling}"
            );
        }
        ensure!(
            (0..=1_000_000).contains(&self.pagination.max_offset),
            "pagination offset must be 0..1000000"
        );
        ensure!(
            (512..=8192).contains(&self.pagination.max_cursor_bytes),
            "cursor size must be 512..8192 bytes"
        );
        ensure!(
            self.web.gallery_page_size > 0 && self.web.gallery_page_size <= self.gallery.max_limit,
            "web page size exceeds gallery limit"
        );
        ensure!(
            (1..=10000).contains(&self.web.image_cache_entries)
                && (1..=31536000).contains(&self.web.image_cache_seconds)
                && self.web.query_retries <= 5
                && self.web.query_stale_seconds <= 86400,
            "invalid image cache capacity, cache lifetime, or query retry budget"
        );
        ensure!(
            self.redis_budget.reserved_commands < self.redis_budget.monthly_commands,
            "Redis reserve must be smaller than the monthly budget"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn settings() -> serde_json::Value {
        serde_json::from_str(include_str!("../config/runtime.json")).unwrap()
    }

    #[test]
    fn rejects_invalid_resource_budgets_and_contradictory_deadlines() {
        for (group, field, value) in [
            ("database", "max_connections", 0),
            ("database", "max_connections", 257),
            ("database", "acquire_timeout_ms", 99),
            ("database", "statement_timeout_ms", 0),
            ("database", "lock_timeout_ms", 10001),
            ("database", "idle_transaction_timeout_ms", 0),
            ("database", "migration_timeout_ms", 9999),
            ("http", "json_max_bytes", 1023),
            ("http", "bounded_json_max_bytes", 65537),
            ("http", "body_read_timeout_ms", 0),
            ("http", "cors_max_age_seconds", 86401),
            ("http", "websocket_buffer", 0),
            ("auth", "user_token_seconds", 0),
            ("auth", "admin_token_seconds", 604801),
            ("auth", "reset_token_seconds", 86401),
            ("workers", "approval_delay_minutes", 0),
            ("workers", "approval_poll_seconds", 0),
            ("workers", "approval_batch_size", 1001),
            ("workers", "analytics_poll_seconds", 59),
            ("map", "query_timeout_ms", 10001),
        ] {
            let mut value = {
                let mut config = settings();
                config[group][field] = value.into();
                config
            };
            assert!(
                Limits::parse(&value.to_string()).is_err(),
                "accepted {group}.{field}"
            );
            value[group][field] = serde_json::Value::String("100".into());
            assert!(
                Limits::parse(&value.to_string()).is_err(),
                "accepted text for {group}.{field}"
            );
        }
        let mut config = settings();
        config["http"]["json_max_bytes"] = 1024.into();
        assert!(Limits::parse(&config.to_string()).is_err());
    }

    #[test]
    fn rejects_unsafe_storage_cleanup_leases_and_retry_budgets() {
        for (key, value) in [
            ("upload_lease_seconds", 0),
            ("upload_lease_seconds", 124),
            ("upload_lease_seconds", 3601),
            ("orphan_scan_seconds", 29),
            ("orphan_scan_seconds", 3601),
            ("orphan_batch_size", 0),
            ("orphan_batch_size", 1001),
            ("orphan_retry_initial_seconds", 299),
            ("orphan_retry_max_seconds", 299),
            ("orphan_retry_max_seconds", 31_536_001),
            ("cleanup_poll_seconds", 0),
            ("cleanup_poll_seconds", 61),
            ("cleanup_lease_seconds", 9),
            ("cleanup_lease_seconds", 3601),
            ("cleanup_request_timeout_seconds", 0),
            ("cleanup_request_timeout_seconds", 86),
            ("retry_initial_seconds", 0),
            ("retry_max_seconds", 4),
            ("retry_max_seconds", 86401),
        ] {
            let mut data = settings();
            data["storage"][key] = value.into();
            assert!(Limits::parse(&data.to_string()).is_err(), "{key}={value}");
        }
    }

    #[test]
    fn rejects_unbounded_city_services_and_summary_sizes() {
        for (section, key, value) in [
            ("web", "request_timeout_ms", 999),
            ("web", "request_timeout_ms", 30000),
            ("web", "search_debounce_ms", 99),
            ("web", "saved_upload_refresh_ms", 499),
            ("city_services", "request_timeout_ms", 99),
            ("city_services", "request_timeout_ms", 30001),
            ("city_services", "total_timeout_ms", 8000),
            ("city_services", "total_timeout_ms", 60001),
            ("city_services", "max_response_bytes", 1023),
            ("city_services", "max_response_bytes", 4194305),
            ("city_services", "max_enrichments", 21),
            ("summaries", "leaderboard", 0),
            ("summaries", "leaderboard", 1001),
            ("summaries", "neighborhoods", 5001),
            ("summaries", "city_neighborhoods", 0),
            ("summaries", "related_photos", 51),
        ] {
            let mut data = settings();
            data[section][key] = value.into();
            assert!(
                Limits::parse(&data.to_string()).is_err(),
                "{section}.{key}={value}"
            );
        }
        for key in ["wikipedia_url", "capitals_url"] {
            for address in [
                "http://example.test",
                "https://private:secret@example.test",
                "https://example.test/?token=private",
                "https://example.test/#private",
            ] {
                let mut data = settings();
                data["city_services"][key] = address.into();
                assert!(Limits::parse(&data.to_string()).is_err(), "{key}");
            }
        }
    }

    #[test]
    fn rejects_invalid_list_pages_and_browser_retry_budgets() {
        let base = settings();
        for (name, page) in base["pages"].as_object().unwrap() {
            for (key, value) in [
                ("default_limit", 0),
                ("max_limit", 0),
                ("default_limit", page["max_limit"].as_i64().unwrap() + 1),
                ("max_limit", 20001),
            ] {
                let mut data = base.clone();
                data["pages"][name][key] = value.into();
                assert!(
                    Limits::parse(&data.to_string()).is_err(),
                    "pages.{name}.{key}={value}"
                );
            }
        }
        for (key, value) in [
            ("query_retries", 6),
            ("query_stale_seconds", 86401),
            ("image_cache_entries", 10001),
            ("image_cache_seconds", 31536001),
        ] {
            let mut data = base.clone();
            data["web"][key] = value.into();
            assert!(
                Limits::parse(&data.to_string()).is_err(),
                "web.{key}={value}"
            );
        }
    }

    #[test]
    fn validates_effective_budgets_after_environment_overrides() {
        let mut data = settings();
        data["database"]["max_connections"] = 257.into();
        let text = data.to_string();
        assert!(Limits::parse(&text).is_err());
        let limits = Limits::parse_with_overrides(&text, |limits| {
            limits.database.max_connections = 20.try_into().unwrap();
            Ok(())
        })
        .unwrap();
        assert_eq!(limits.database.max_connections.get(), 20);
        assert!(
            Limits::parse_with_overrides(&text, |limits| {
                limits.database.max_connections = 258.try_into().unwrap();
                Ok(())
            })
            .is_err()
        );
        data["database"]["max_connections"] = "malformed".into();
        assert!(Limits::parse_with_overrides(&data.to_string(), |_| Ok(())).is_err());
    }

    #[test]
    fn rejects_unbounded_password_work() {
        for (key, value) in [
            ("workers", 0),
            ("workers", 9),
            ("work_timeout_ms", 0),
            ("work_timeout_ms", 30001),
            ("max_verify_bytes", 71),
            ("max_verify_bytes", 4097),
            ("max_verify_cost", 11),
            ("max_verify_cost", 17),
        ] {
            let mut data = settings();
            data["passwords"][key] = value.into();
            assert!(Limits::parse(&data.to_string()).is_err(), "{key}={value}");
        }
    }

    #[test]
    fn rejects_unbounded_image_work_and_invalid_deadlines() {
        for (key, value) in [
            ("workers", 0),
            ("workers", 5),
            ("concurrent_uploads", 0),
            ("concurrent_uploads", 9),
            ("max_input_bytes", 0),
            ("max_input_bytes", 33_554_433),
            ("max_pixels", 0),
            ("max_pixels", 64_000_001),
            ("max_dimension", 0),
            ("max_dimension", 32769),
            ("max_decoded_bytes", 0),
            ("max_decoded_bytes", 268_435_457),
            ("work_timeout_ms", 0),
            ("work_timeout_ms", 120001),
            ("upload_timeout_ms", 59999),
            ("upload_timeout_ms", 180001),
            ("scan_timeout_ms", 0),
            ("scan_timeout_ms", 30001),
            ("max_field_bytes", 0),
            ("max_fields", 4),
            ("max_fields", 33),
            ("max_provider_response_bytes", 1_048_577),
        ] {
            let mut data = settings();
            data["images"][key] = value.into();
            assert!(Limits::parse(&data.to_string()).is_err(), "{key}={value}");
        }
    }

    #[test]
    fn rejects_invalid_wait_unknown_keys_and_over_budget_reserves() {
        for (section, key, value) in [
            ("queue", "poll_seconds", 0),
            ("redis_budget", "reserved_commands", 100000),
            ("cache", "fetch_lanes", 0),
            ("cache", "freshness_timeout_ms", 99),
            ("cache", "freshness_timeout_ms", 5001),
            ("cache", "cleanup_interval_seconds", 29),
            ("cache", "cleanup_interval_seconds", 3601),
            ("cache", "maintenance_timeout_ms", 99),
            ("cache", "maintenance_timeout_ms", 5001),
            ("cache", "cleanup_batch_size", 0),
            ("cache", "cleanup_batch_size", 10001),
            ("pagination", "max_offset", -1),
            ("pagination", "max_offset", 1_000_001),
            ("pagination", "max_cursor_bytes", 511),
            ("pagination", "max_cursor_bytes", 8193),
            ("gallery", "max_limit", 1001),
            ("map", "nearby_page_size", 0),
            ("map", "nearby_page_size", 10001),
            ("map", "nearby_max_limit", 20001),
            ("map", "max_nearby_radius_m", 0),
            ("map", "max_nearby_radius_m", 20_100_001),
        ] {
            let mut data = settings();
            data[section][key] = value.into();
            assert!(Limits::parse(&data.to_string()).is_err());
        }
        let mut data = settings();
        data["queue"]["poll_second"] = 20.into();
        assert!(Limits::parse(&data.to_string()).is_err());
    }

    #[test]
    fn rejects_unbounded_saved_uploads_and_invalid_recovery_settings() {
        for (key, value) in [
            ("offline_max_entries", 0),
            ("offline_max_entries", 1001),
            ("offline_max_bytes", 20_971_519),
            ("offline_max_bytes", 1_073_741_825),
            ("offline_page_size", 0),
            ("offline_page_size", 51),
            ("offline_retry_delay_seconds", 0),
            ("offline_retry_delay_seconds", 3601),
            ("offline_lease_margin_ms", 999),
            ("offline_lease_margin_ms", 60_001),
        ] {
            let mut data = settings();
            data["web"][key] = value.into();
            assert!(Limits::parse(&data.to_string()).is_err(), "{key}={value}");
        }
    }

    #[test]
    fn rejects_unsafe_job_leases_and_attempt_budgets() {
        for (key, value) in [
            ("lease_seconds", 0),
            ("job_timeout_seconds", 300),
            ("http_timeout_seconds", 241),
            ("job_max_attempts", 0),
            ("job_max_attempts", 101),
            ("recovery_batch_size", 0),
            ("poll_seconds", 61),
        ] {
            let mut data = settings();
            data["queue"][key] = value.into();
            assert!(Limits::parse(&data.to_string()).is_err(), "{key}={value}");
        }
    }

    #[test]
    fn rejects_unsafe_ocr_endpoints() {
        for endpoint in [
            "not a URL",
            "http://example.com/ocr",
            "https://user:password@example.com/ocr",
            "https://example.com/ocr?token=secret",
            "https://example.com/ocr#fragment",
        ] {
            let mut data = settings();
            data["ocr"]["endpoint"] = endpoint.into();
            assert!(Limits::parse(&data.to_string()).is_err());
        }
    }

    #[test]
    fn shutdown_budgets_fit_inside_the_render_termination_window() {
        for (key, value) in [
            ("grace_seconds", 0),
            ("grace_seconds", 26),
            ("release_margin_seconds", 0),
            ("release_margin_seconds", 25),
            ("runtime_timeout_ms", 99),
            ("runtime_timeout_ms", 3001),
        ] {
            let mut data = settings();
            data["shutdown"][key] = value.into();
            assert!(Limits::parse(&data.to_string()).is_err(), "{key}");
        }
        for (grace, margin, runtime) in [(2, 1, 100), (25, 24, 3000)] {
            let mut data = settings();
            data["shutdown"] = serde_json::json!({
                "grace_seconds": grace,
                "release_margin_seconds": margin,
                "runtime_timeout_ms": runtime,
            });
            Limits::parse(&data.to_string()).unwrap();
        }
    }

    #[test]
    fn rejects_invalid_geolocation_timeouts() {
        for value in [0, 61] {
            let mut data = settings();
            data["web"]["geolocation_timeout_seconds"] = value.into();
            assert!(Limits::parse(&data.to_string()).is_err());
        }
    }

    #[test]
    fn rejects_invalid_email_timeouts() {
        for value in [0, 99, 30001] {
            let mut data = settings();
            data["email"]["request_timeout_ms"] = value.into();
            assert!(Limits::parse(&data.to_string()).is_err());
        }
    }

    #[test]
    fn rejects_disabled_or_unbounded_abuse_controls() {
        for (key, value) in [
            ("redis_connect_timeout_ms", 0),
            ("redis_response_timeout_ms", 30001),
            ("max_forwarded_hops", 0),
            ("max_forwarded_hops", 65),
        ] {
            let mut data = settings();
            data["security"][key] = value.into();
            assert!(Limits::parse(&data.to_string()).is_err());
        }
        for section in [
            "register",
            "login",
            "forgot_password",
            "reset_password",
            "admin_login",
            "place_search",
            "comment",
            "report",
        ] {
            for (key, value) in [
                ("requests", 0),
                ("requests", 1000001),
                ("window_seconds", 0),
                ("window_seconds", 604801),
            ] {
                let mut data = settings();
                data["security"][section][key] = value.into();
                assert!(Limits::parse(&data.to_string()).is_err());
            }
        }
        let mut data = settings();
        data["uploads_per_ip_per_day"] = 0.into();
        assert!(Limits::parse(&data.to_string()).is_err());
    }

    #[test]
    fn rejects_shared_development_ports() {
        let mut data = settings();
        data["web"]["live_dev_port"] = data["web"]["dev_port"].clone();
        assert!(Limits::parse(&data.to_string()).is_err());
    }

    #[test]
    fn rejects_invalid_capacity_page_size_and_overflow() {
        let mut data = settings();
        data["cache"]["max_bytes"] = 1.into();
        assert!(Limits::parse(&data.to_string()).is_err());
        let mut data = settings();
        data["web"]["gallery_page_size"] = 1000.into();
        assert!(Limits::parse(&data.to_string()).is_err());
        let mut data = settings();
        data["queue"]["lease_seconds"] = u64::MAX.into();
        assert!(Limits::parse(&data.to_string()).is_err());
    }
    #[test]
    fn rejects_unbounded_location_evidence() {
        for value in [0, 65537] {
            let mut data = settings();
            data["location_repairs"]["max_evidence_bytes"] = value.into();
            assert!(Limits::parse(&data.to_string()).is_err());
        }
    }
    #[test]
    fn rejects_unbounded_map_work() {
        for (key, value) in [
            ("max_cells", 0),
            ("max_cells", 4097),
            ("grid_pixels", 31),
            ("query_timeout_ms", 0),
            ("move_debounce_ms", 0),
            ("query_gc_seconds", 61),
            ("heat_radius_pixels", 0),
            ("heat_blur_pixels", 0),
            ("detail_zoom", 23),
        ] {
            let mut data = settings();
            data["map"][key] = value.into();
            assert!(Limits::parse(&data.to_string()).is_err(), "{key}");
        }
    }
    #[test]
    fn rejects_invalid_geocoding_limits() {
        for (key, value) in [
            ("request_timeout_ms", 0),
            ("total_timeout_ms", 6000),
            ("min_interval_ms", 999),
            ("min_interval_ms", 60001),
            ("failure_cooldown_seconds", 0),
            ("positive_ttl_seconds", 0),
            ("negative_ttl_seconds", 86401),
            ("max_entries", 0),
            ("max_response_bytes", 1048577),
        ] {
            let mut data = settings();
            data["geocoding"][key] = value.into();
            assert!(Limits::parse(&data.to_string()).is_err(), "{key}");
        }
        for url in [
            "http://example.com/search",
            "https://user:pass@example.com/search",
            "https://example.com/search?q=x",
            "not a URL",
        ] {
            let mut data = settings();
            data["geocoding"]["search_url"] = url.into();
            assert!(Limits::parse(&data.to_string()).is_err(), "{url}");
        }
    }
}
