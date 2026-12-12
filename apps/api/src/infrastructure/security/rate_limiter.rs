use crate::limits::{RateLimitPolicy, SecurityLimits};
use redis::{
    Client, RedisError,
    aio::{ConnectionManager, ConnectionManagerConfig},
};
use std::{
    io,
    num::NonZeroU32,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, OnceCell};

const MAX_CONNECTION_IDLE: Duration = Duration::from_secs(300);

const ACQUIRE: &str = r#"
    local current = tonumber(redis.call('GET', KEYS[1]) or '0')
    local ttl = redis.call('TTL', KEYS[1])
    if ttl == -1 then
        redis.call('EXPIRE', KEYS[1], ARGV[2])
        ttl = tonumber(ARGV[2])
    end
    if current >= tonumber(ARGV[1]) then return math.max(ttl, 1) end
    local count = redis.call('INCR', KEYS[1])
    if count == 1 then redis.call('EXPIRE', KEYS[1], ARGV[2]) end
    return 0
"#;

struct ConnectionState {
    slot: Arc<OnceCell<ConnectionManager>>,
    last_used: Instant,
}

/// Shared abuse-control connection. Backend errors never grant permission.
pub struct RateLimiter {
    client: Client,
    // Each generation shares initialization without holding this lock during I/O.
    connection: Mutex<ConnectionState>,
    connect_timeout: Duration,
    response_timeout: Duration,
}

impl RateLimiter {
    pub fn new(client: Client, limits: &SecurityLimits) -> Self {
        Self {
            client,
            connection: Mutex::new(ConnectionState {
                slot: Arc::new(OnceCell::new()),
                last_used: Instant::now(),
            }),
            connect_timeout: Duration::from_millis(limits.redis_connect_timeout_ms.into()),
            response_timeout: Duration::from_millis(limits.redis_response_timeout_ms.into()),
        }
    }

    async fn connection_slot(&self) -> Arc<OnceCell<ConnectionManager>> {
        let mut state = self.connection.lock().await;
        let now = Instant::now();
        // Redis can close an idle socket. Refresh before EVAL because replaying it can count twice.
        if now.duration_since(state.last_used) >= MAX_CONNECTION_IDLE {
            state.slot = Arc::new(OnceCell::new());
        }
        state.last_used = now;
        state.slot.clone()
    }

    async fn connection(
        &self,
        slot: &OnceCell<ConnectionManager>,
    ) -> Result<ConnectionManager, RedisError> {
        slot.get_or_try_init(|| async {
            ConnectionManager::new_with_config(
                self.client.clone(),
                ConnectionManagerConfig::new()
                    .set_connection_timeout(Some(self.connect_timeout))
                    .set_response_timeout(Some(self.response_timeout))
                    .set_number_of_retries(0),
            )
            .await
        })
        .await
        .cloned()
    }

    /// Atomically claim a slot in a window starting at the first counted attempt.
    ///
    /// Returns the remaining wait for an exhausted limit, or `None` on admission.
    /// An unavailable backend returns an error and never grants permission.
    /// The deadline includes waiting for another request to initialize the connection.
    pub async fn check(
        &self,
        key: &str,
        policy: &RateLimitPolicy,
    ) -> Result<Option<NonZeroU32>, RedisError> {
        if policy.requests == 0 || policy.window_seconds == 0 {
            return Err(RedisError::from((
                redis::ErrorKind::InvalidClientConfig,
                "Rate limits must be positive",
            )));
        }
        let slot = self.connection_slot().await;
        let result = tokio::time::timeout(self.connect_timeout + self.response_timeout, async {
            let mut connection = self.connection(&slot).await?;
            // EVAL avoids extra SCRIPT LOAD/EVALSHA requests after provider cache resets.
            redis::cmd("EVAL")
                .arg(ACQUIRE)
                .arg(1)
                .arg(format!("abuse:{key}"))
                .arg(policy.requests)
                .arg(policy.window_seconds)
                .query_async::<u32>(&mut connection)
                .await
        })
        .await
        .unwrap_or_else(|_| {
            Err(RedisError::from(io::Error::new(
                io::ErrorKind::TimedOut,
                "Rate limit backend deadline exceeded",
            )))
        });
        if result.as_ref().is_err_and(|error| {
            error.is_timeout() || error.is_io_error() || error.is_unrecoverable_error()
        }) {
            let mut current = self.connection.lock().await;
            // An older failed request must not discard a replacement connection.
            if Arc::ptr_eq(&current.slot, &slot) {
                current.slot = Arc::new(OnceCell::new());
            }
        }
        // Never retry an uncertain EVAL: its quota claim may already have executed.
        result.map(NonZeroU32::new)
    }
}

#[cfg(test)]
mod tests;
