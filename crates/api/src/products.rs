//! Read-only product discovery. Network calls finish before catalog writes start.
mod parse;
#[cfg(test)]
mod tests;

use open_tappd_domain::codes::{ProductHint, Source};
use reqwest::{Client, StatusCode, header};
use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;
use uuid::Uuid;

const BODY_LIMIT: usize = 512 * 1024;
const MAX_CACHE: usize = 1024;
const MINUTE: Duration = Duration::from_secs(60);

#[derive(Clone, Default)]
pub(crate) struct Suggestions {
    pub hints: Vec<ProductHint>,
    pub unavailable: bool,
}

#[derive(Default)]
struct Budget {
    calls: VecDeque<Instant>,
    cooldown: Option<Instant>,
}

impl Budget {
    fn allow(&mut self, now: Instant, limit: usize) -> bool {
        if self.cooldown.is_some_and(|until| until > now) {
            return false;
        }
        while self
            .calls
            .front()
            .is_some_and(|time| now.duration_since(*time) >= MINUTE)
        {
            self.calls.pop_front();
        }
        if self.calls.len() >= limit {
            return false;
        }
        self.calls.push_back(now);
        true
    }
}

#[derive(Default)]
struct Recent {
    cache: HashMap<String, (Instant, Suggestions)>,
    off: Budget,
    kassal: Budget,
    users: HashMap<Uuid, Budget>,
}

pub struct Sources {
    client: Client,
    off_url: Option<String>,
    staging: bool,
    kassal_url: String,
    key: Option<header::HeaderValue>,
    recent: Mutex<Recent>,
    // Serialize identical misses, skip a duplicate call after another scan fills the cache.
    slots: [Semaphore; 8],
}

impl Sources {
    pub fn from_env() -> Option<Self> {
        let mode = std::env::var("OPENFOODFACTS_MODE").unwrap_or_else(|_| "staging".into());
        let off_url = match mode.as_str() {
            "live" => Some("https://world.openfoodfacts.org/api/v3/product"),
            "staging" => Some("https://world.openfoodfacts.net/api/v3/product"),
            "off" => None,
            _ => {
                tracing::warn!("Invalid OPENFOODFACTS_MODE, skipping Open Food Facts");
                None
            }
        };
        let key = std::env::var("KASSALAPP_API_KEY").ok();
        Self::new(
            off_url,
            mode == "staging",
            "https://kassal.app/api/v1/products/ean",
            key.as_deref(),
        )
    }

    fn new(
        off_url: Option<&str>,
        staging: bool,
        kassal_url: &str,
        key: Option<&str>,
    ) -> Option<Self> {
        let key = key
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|token| {
                let mut header = header::HeaderValue::from_str(&format!("Bearer {token}")).ok()?;
                header.set_sensitive(true);
                Some(header)
            });
        if off_url.is_none() && key.is_none() {
            return None;
        }
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!(
                "OpenDrinks/",
                env!("CARGO_PKG_VERSION"),
                " (https://open-drink.bjoroy.me)"
            ))
            .connect_timeout(Duration::from_millis(1200))
            .timeout(Duration::from_millis(2400))
            .build()
            .ok()?;
        Some(Self {
            client,
            off_url: off_url.map(str::to_owned),
            staging,
            kassal_url: kassal_url.to_owned(),
            key,
            recent: Mutex::default(),
            slots: std::array::from_fn(|_| Semaphore::new(1)),
        })
    }

    pub(crate) fn has_hint(&self, code: &str, source: Source) -> bool {
        self.cached(code)
            .is_some_and(|r| r.hints.iter().any(|h| h.source == source))
    }

    fn cached(&self, code: &str) -> Option<Suggestions> {
        let recent = self.recent.lock().ok()?;
        recent
            .cache
            .get(code)
            .filter(|(expiry, _)| *expiry > Instant::now())
            .map(|(_, value)| value.clone())
    }

    /// Only accepts a previously checked GTIN-14. No user information leaves this process.
    pub(crate) async fn suggest(&self, code: &str, user: Uuid) -> Suggestions {
        let unavailable = Suggestions {
            unavailable: true,
            ..Default::default()
        };
        if let Some(hit) = self.cached(code) {
            return hit;
        }
        let index = code.bytes().fold(0usize, |sum, b| {
            (sum * 3 + usize::from(b)) % self.slots.len()
        });
        let Ok(Ok(_permit)) =
            tokio::time::timeout(Duration::from_secs(3), self.slots[index].acquire()).await
        else {
            return unavailable;
        };
        if let Some(hit) = self.cached(code) {
            return hit;
        }
        {
            let Ok(mut recent) = self.recent.lock() else {
                return unavailable;
            };
            let now = Instant::now();
            recent.users.retain(|_, budget| {
                budget
                    .calls
                    .back()
                    .is_some_and(|t| now.duration_since(*t) < MINUTE)
            });
            if recent.users.len() >= 1024 && !recent.users.contains_key(&user) {
                return unavailable;
            }
            if !recent.users.entry(user).or_default().allow(now, 12) {
                return unavailable;
            }
        }
        let mut result = Suggestions::default();
        let external = open_tappd_domain::codes::retail_code(code);
        if let Some(url) = &self.off_url {
            let mut request = self.client.get(format!("{url}/{external}")).query(&[(
                "fields",
                "code,product_name,product_name_no,brands,nutriments,categories_tags",
            )]);
            if self.staging {
                request = request.basic_auth("off", Some("off"));
            }
            match self.fetch(Source::OpenFoodFacts, request, code).await {
                Ok(hints) => result.hints = hints,
                Err(()) => result.unavailable = true,
            }
        }
        if result.hints.is_empty()
            && let Some(key) = &self.key
        {
            let request = self
                .client
                .get(format!("{}/{external}", self.kassal_url))
                .header(header::AUTHORIZATION, key.clone());
            match self.fetch(Source::Kassalapp, request, code).await {
                Ok(hints) => result.hints = hints,
                Err(()) => result.unavailable = true,
            }
        }
        if !result.hints.is_empty() {
            result.unavailable = false;
        }
        if !result.unavailable
            && let Ok(mut recent) = self.recent.lock()
        {
            let now = Instant::now();
            let ttl = if result.hints.is_empty() {
                Duration::from_secs(600)
            } else {
                Duration::from_secs(21600)
            };
            if recent.cache.len() >= MAX_CACHE {
                recent.cache.retain(|_, (expires, _)| *expires > now);
                if recent.cache.len() >= MAX_CACHE
                    && let Some(key) = recent
                        .cache
                        .iter()
                        .min_by_key(|(_, entry)| entry.0)
                        .map(|(key, _)| key.clone())
                {
                    recent.cache.remove(&key);
                }
            }
            recent
                .cache
                .insert(code.into(), (now + ttl, result.clone()));
        }
        result
    }

    async fn fetch(
        &self,
        source: Source,
        request: reqwest::RequestBuilder,
        code: &str,
    ) -> Result<Vec<ProductHint>, ()> {
        {
            let mut recent = self.recent.lock().map_err(|_| ())?;
            let now = Instant::now();
            let allowed = match source {
                Source::OpenFoodFacts => recent.off.allow(now, 15),
                Source::Kassalapp => recent.kassal.allow(now, 60),
                Source::Manual => false,
            };
            if !allowed {
                return Err(());
            }
        }
        let mut response = request
            .header(header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|_| ())?;
        match response.status() {
            StatusCode::NOT_FOUND => return Ok(Vec::new()),
            StatusCode::OK => {}
            status => {
                if matches!(status.as_u16(), 401 | 403 | 429) {
                    let seconds = response
                        .headers()
                        .get(header::RETRY_AFTER)
                        .and_then(|h| h.to_str().ok()?.parse::<u64>().ok())
                        .unwrap_or(60)
                        .clamp(1, 86400);
                    let mut recent = self.recent.lock().map_err(|_| ())?;
                    let budget = match source {
                        Source::OpenFoodFacts => &mut recent.off,
                        Source::Kassalapp => &mut recent.kassal,
                        Source::Manual => return Err(()),
                    };
                    budget.cooldown = Some(Instant::now() + Duration::from_secs(seconds));
                    tracing::warn!(
                        provider = source.key(),
                        status = status.as_u16(),
                        "Barcode source temporarily unavailable"
                    );
                }
                return Err(());
            }
        }
        if response
            .content_length()
            .is_some_and(|n| n > BODY_LIMIT as u64)
        {
            return Err(());
        }
        let mut data = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| ())? {
            if data.len() + chunk.len() > BODY_LIMIT {
                return Err(());
            }
            data.extend_from_slice(&chunk);
        }
        parse::hints(source, code, &data)
    }
}
