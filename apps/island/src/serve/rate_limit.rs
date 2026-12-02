//! Per-IP and per-account token-bucket rate limiter (`PORT-04`).
//!
//! Uses an injectable [`Clock`] (plus direct `*_at` methods) so rate limiting
//! is deterministic in tests while running on a monotonic system clock in
//! production.

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use warp::http::StatusCode;
use warp::Filter;

/// Time source in milliseconds for token-bucket replenishment.
pub trait Clock: Send + Sync {
    fn now_ms(&self) -> u64;
}

/// Monotonic wall-clock source immune to NTP step-backs.
#[derive(Debug)]
pub struct SystemClock {
    origin: Instant,
}

impl SystemClock {
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        self.origin.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
    }
}

/// Deterministic clock for rate-limiter tests.
#[derive(Debug, Default)]
pub struct ManualClock {
    now_ms: AtomicU64,
}

impl ManualClock {
    pub fn new(initial_ms: u64) -> Self {
        Self {
            now_ms: AtomicU64::new(initial_ms),
        }
    }

    pub fn advance_ms(&self, delta_ms: u64) {
        let mut current = self.now_ms.load(Ordering::Relaxed);
        loop {
            let next = current.saturating_add(delta_ms);
            match self.now_ms.compare_exchange_weak(
                current,
                next,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(observed) => current = observed,
            }
        }
    }

    pub fn set_ms(&self, now_ms: u64) {
        self.now_ms.store(now_ms, Ordering::Relaxed);
    }
}

impl Clock for ManualClock {
    fn now_ms(&self) -> u64 {
        self.now_ms.load(Ordering::Relaxed)
    }
}

/// Token-bucket parameters for a single dimension (IP or external account).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TokenBucketConfig {
    pub capacity: u32,
    pub refill_per_sec: f64,
}

impl TokenBucketConfig {
    pub fn new(capacity: u32, refill_per_sec: f64) -> Self {
        Self {
            capacity,
            refill_per_sec,
        }
    }
}

/// Configuration for [`RateLimiter`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RateLimitConfig {
    pub per_ip: TokenBucketConfig,
    pub per_account: TokenBucketConfig,
    pub max_tracked_keys: usize,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            per_ip: TokenBucketConfig::new(60, 10.0),
            per_account: TokenBucketConfig::new(30, 5.0),
            max_tracked_keys: 10_000,
        }
    }
}

/// Decision returned when evaluating a request against one or more buckets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateLimitDecision {
    Allowed,
    Limited { retry_after_secs: u64 },
}

#[derive(Debug, Clone, Copy)]
struct Bucket {
    tokens: f64,
    last_refill_ms: u64,
}

#[derive(Debug, Default)]
struct RateLimiterState {
    ip_buckets: BTreeMap<IpAddr, Bucket>,
    account_buckets: BTreeMap<String, Bucket>,
}

/// Thread-safe, bounded per-IP and per-account token-bucket rate limiter.
#[derive(Clone)]
pub struct RateLimiter {
    config: RateLimitConfig,
    clock: Arc<dyn Clock>,
    state: Arc<Mutex<RateLimiterState>>,
}

impl std::fmt::Debug for RateLimiter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RateLimiter")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl RateLimiter {
    pub fn new(config: RateLimitConfig) -> Self {
        Self::with_clock(config, Arc::new(SystemClock::new()))
    }

    pub fn with_clock(config: RateLimitConfig, clock: Arc<dyn Clock>) -> Self {
        Self {
            config,
            clock,
            state: Arc::new(Mutex::new(RateLimiterState::default())),
        }
    }

    pub fn check_ip(&self, ip: IpAddr) -> RateLimitDecision {
        self.check_ip_at(ip, self.clock.now_ms())
    }

    pub fn check_account(&self, account_id: &str) -> RateLimitDecision {
        self.check_account_at(account_id, self.clock.now_ms())
    }

    pub fn check_request(&self, ip: IpAddr, account_id: Option<&str>) -> RateLimitDecision {
        self.check_request_at(ip, account_id, self.clock.now_ms())
    }

    pub fn check_ip_at(&self, ip: IpAddr, now_ms: u64) -> RateLimitDecision {
        self.check_request_at(ip, None, now_ms)
    }

    pub fn check_account_at(&self, account_id: &str, now_ms: u64) -> RateLimitDecision {
        if account_id.trim().is_empty() {
            return RateLimitDecision::Limited {
                retry_after_secs: 1,
            };
        }
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let max_keys = self.config.max_tracked_keys;
        let cfg = self.config.per_account;
        let Some(mut bucket) = prepare_bucket(&state.account_buckets, account_id, cfg, now_ms)
        else {
            return RateLimitDecision::Limited {
                retry_after_secs: 1,
            };
        };
        let decision = evaluate_bucket(&bucket, cfg);
        if matches!(decision, RateLimitDecision::Allowed) {
            bucket.tokens -= 1.0;
        }
        store_bucket(
            &mut state.account_buckets,
            account_id.to_string(),
            bucket,
            max_keys,
        );
        decision
    }

    /// Check both per-IP and optional per-account buckets atomically.
    ///
    /// Neither bucket consumes a token if the other bucket rejects the request.
    pub fn check_request_at(
        &self,
        ip: IpAddr,
        account_id: Option<&str>,
        now_ms: u64,
    ) -> RateLimitDecision {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let max_keys = self.config.max_tracked_keys;

        let Some(mut ip_bucket) =
            prepare_bucket(&state.ip_buckets, &ip, self.config.per_ip, now_ms)
        else {
            return RateLimitDecision::Limited {
                retry_after_secs: 1,
            };
        };
        let ip_decision = evaluate_bucket(&ip_bucket, self.config.per_ip);

        let account_eval = match account_id {
            Some(acct) if !acct.trim().is_empty() => {
                let Some(acct_bucket) = prepare_bucket(
                    &state.account_buckets,
                    acct,
                    self.config.per_account,
                    now_ms,
                ) else {
                    return RateLimitDecision::Limited {
                        retry_after_secs: 1,
                    };
                };
                let decision = evaluate_bucket(&acct_bucket, self.config.per_account);
                Some((acct.to_string(), acct_bucket, decision))
            }
            Some(_) => {
                return RateLimitDecision::Limited {
                    retry_after_secs: 1,
                };
            }
            None => None,
        };

        let wait_ip = match ip_decision {
            RateLimitDecision::Allowed => 0,
            RateLimitDecision::Limited { retry_after_secs } => retry_after_secs,
        };
        let wait_acct = match &account_eval {
            Some((_, _, RateLimitDecision::Limited { retry_after_secs })) => *retry_after_secs,
            _ => 0,
        };

        if wait_ip > 0 || wait_acct > 0 {
            store_bucket(&mut state.ip_buckets, ip, ip_bucket, max_keys);
            if let Some((acct, acct_bucket, _)) = account_eval {
                store_bucket(&mut state.account_buckets, acct, acct_bucket, max_keys);
            }
            return RateLimitDecision::Limited {
                retry_after_secs: wait_ip.max(wait_acct).max(1),
            };
        }

        ip_bucket.tokens -= 1.0;
        store_bucket(&mut state.ip_buckets, ip, ip_bucket, max_keys);
        if let Some((acct, mut acct_bucket, _)) = account_eval {
            acct_bucket.tokens -= 1.0;
            store_bucket(&mut state.account_buckets, acct, acct_bucket, max_keys);
        }
        RateLimitDecision::Allowed
    }
}

fn prepare_bucket<K, Q>(
    map: &BTreeMap<K, Bucket>,
    key: &Q,
    config: TokenBucketConfig,
    now_ms: u64,
) -> Option<Bucket>
where
    K: Ord + std::borrow::Borrow<Q>,
    Q: Ord + ?Sized,
{
    if config.capacity == 0 || !config.refill_per_sec.is_finite() || config.refill_per_sec <= 0.0 {
        return None;
    }
    let mut bucket = map.get(key).copied().unwrap_or(Bucket {
        tokens: f64::from(config.capacity),
        last_refill_ms: now_ms,
    });
    if now_ms > bucket.last_refill_ms {
        let elapsed_secs = (now_ms - bucket.last_refill_ms) as f64 / 1000.0;
        let replenished = elapsed_secs * config.refill_per_sec;
        bucket.tokens = (bucket.tokens + replenished).min(f64::from(config.capacity));
        bucket.last_refill_ms = now_ms;
    }
    Some(bucket)
}

fn evaluate_bucket(bucket: &Bucket, config: TokenBucketConfig) -> RateLimitDecision {
    if bucket.tokens >= 1.0 {
        RateLimitDecision::Allowed
    } else {
        let deficit = (1.0 - bucket.tokens).max(0.0);
        let secs = (deficit / config.refill_per_sec).ceil();
        let retry_after_secs = if secs.is_finite() && secs >= 1.0 {
            secs as u64
        } else {
            1
        };
        RateLimitDecision::Limited { retry_after_secs }
    }
}

fn store_bucket<K: Ord + Clone>(
    map: &mut BTreeMap<K, Bucket>,
    key: K,
    bucket: Bucket,
    max_tracked_keys: usize,
) {
    if max_tracked_keys == 0 {
        return;
    }
    if !map.contains_key(&key) && map.len() >= max_tracked_keys {
        if let Some(oldest_key) = map
            .iter()
            .min_by_key(|(_, entry)| entry.last_refill_ms)
            .map(|(k, _)| k.clone())
        {
            map.remove(&oldest_key);
        }
    }
    map.insert(key, bucket);
}

/// Warp rejection emitted when a caller exhausts a rate-limit token bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimited {
    pub retry_after_secs: u64,
}

impl warp::reject::Reject for RateLimited {}

/// Build a `429 Too Many Requests` JSON reply with `Retry-After` and
/// `Cache-Control: no-store`.
pub fn rate_limited_reply(
    retry_after_secs: u64,
) -> warp::reply::WithHeader<warp::reply::WithHeader<warp::reply::WithStatus<warp::reply::Json>>> {
    let wait = retry_after_secs.max(1);
    let body = serde_json::json!({
        "errors": [format!("Too many requests. Retry after {wait} seconds.")],
        "retry_after_secs": wait,
    });
    let reply = warp::reply::with_status(warp::reply::json(&body), StatusCode::TOO_MANY_REQUESTS);
    let reply = warp::reply::with_header(reply, "retry-after", wait.to_string());
    warp::reply::with_header(reply, "cache-control", "no-store")
}

/// Warp filter enforcing per-IP rate limiting before route execution.
pub fn rate_limit_filter(
    limiter: RateLimiter,
) -> impl Filter<Extract = (), Error = warp::Rejection> + Clone {
    warp::addr::remote()
        .and_then(move |remote: Option<SocketAddr>| {
            let limiter = limiter.clone();
            async move {
                let ip = remote
                    .map(|addr| addr.ip())
                    .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
                match limiter.check_ip(ip) {
                    RateLimitDecision::Allowed => Ok(()),
                    RateLimitDecision::Limited { retry_after_secs } => {
                        Err(warp::reject::custom(RateLimited { retry_after_secs }))
                    }
                }
            }
        })
        .untuple_one()
}
