//! In-memory cache and singleflight deduplication for completed VOT translations.
//!
//! Never stores OAuth tokens, signing keys, cookies, or request headers.
//! Failed, cancelled, incomplete, invalid, or expired translations are never cached.

use super::TranslationAudio;
use super::TranslationRequest;
use anyhow::{Result, anyhow, bail};
use std::{
    collections::HashMap,
    sync::{
        Arc, Condvar, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use url::Url;

pub(crate) const CACHE_TTL: Duration = Duration::from_secs(30 * 60);
const MAX_CACHE_ENTRIES: usize = 128;
const URL_EXPIRY_SKEW: Duration = Duration::from_secs(30);
const FOLLOWER_WAIT_POLL: Duration = Duration::from_millis(25);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TranslationCacheKey {
    pub video_id: String,
    pub source_language: String,
    pub target_language: String,
    pub use_lively_voice: bool,
}

impl TranslationCacheKey {
    pub(crate) fn from_request(request: &TranslationRequest) -> Self {
        let video_id = {
            let id = request.video_id.trim();
            if id.is_empty() {
                request.video_url.trim().to_owned()
            } else {
                id.to_owned()
            }
        };
        let source_language = match request.source_language.as_deref().map(str::trim) {
            None | Some("") => "auto".to_owned(),
            Some(lang) if lang.eq_ignore_ascii_case("auto") => "auto".to_owned(),
            Some(lang) => lang.to_ascii_lowercase(),
        };
        let target_language = request.target_language.trim().to_ascii_lowercase();
        Self {
            video_id,
            source_language,
            target_language,
            use_lively_voice: request.use_lively_voice,
        }
    }

    pub(crate) fn with_voice_mode(&self, use_lively_voice: bool) -> Self {
        Self {
            use_lively_voice,
            ..self.clone()
        }
    }
}

#[derive(Clone, Debug)]
struct CachedTranslation {
    audio: TranslationAudio,
    created_at: Instant,
    expires_at: Instant,
}

enum InFlightOutcome {
    Running,
    Finished(Result<TranslationAudio, String>),
}

struct InFlight {
    state: Mutex<InFlightOutcome>,
    cv: Condvar,
}

impl InFlight {
    fn new() -> Self {
        Self {
            state: Mutex::new(InFlightOutcome::Running),
            cv: Condvar::new(),
        }
    }

    fn finish(&self, outcome: Result<TranslationAudio, String>) {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = InFlightOutcome::Finished(outcome);
        self.cv.notify_all();
    }
}

#[derive(Default)]
struct CacheState {
    entries: HashMap<TranslationCacheKey, CachedTranslation>,
    in_flight: HashMap<TranslationCacheKey, Arc<InFlight>>,
    live_epoch: u64,
}

struct InFlightGuard<'a> {
    cache: &'a TranslationCache,
    key: TranslationCacheKey,
    in_flight: Arc<InFlight>,
    finished: bool,
}

impl<'a> InFlightGuard<'a> {
    fn finish(mut self, outcome: Result<TranslationAudio, String>) {
        self.finished = true;
        {
            let mut state = self
                .cache
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(current) = state.in_flight.get(&self.key)
                && Arc::ptr_eq(current, &self.in_flight)
            {
                state.in_flight.remove(&self.key);
            }
        }
        self.in_flight.finish(outcome);
    }
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        {
            let mut state = self
                .cache
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(current) = state.in_flight.get(&self.key)
                && Arc::ptr_eq(current, &self.in_flight)
            {
                state.in_flight.remove(&self.key);
            }
        }
        self.in_flight
            .finish(Err("VOT translation worker exited unexpectedly".into()));
    }
}

#[derive(Default)]
pub(crate) struct TranslationCache {
    state: Mutex<CacheState>,
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Parses an ISO 8601 basic UTC timestamp (`YYYYMMDDTHHMMSSZ`) used by `X-Amz-Date`.
fn parse_amz_date_unix_secs(value: &str) -> Option<u64> {
    let b = value.trim().as_bytes();
    if b.len() != 16 || b[8] != b'T' || b[15] != b'Z' {
        return None;
    }
    let digits = |range: std::ops::Range<usize>| -> Option<u64> {
        std::str::from_utf8(&b[range]).ok()?.parse::<u64>().ok()
    };
    let year = digits(0..4)? as i64;
    let month = digits(4..6)? as u32;
    let day = digits(6..8)? as u32;
    let hour = digits(9..11)?;
    let minute = digits(11..13)?;
    let second = digits(13..15)?;
    let max_day = days_in_month(year, month);
    if max_day == 0 || day == 0 || day > max_day || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    // Howard Hinnant's civil-from/to-days algorithm (UTC, Gregorian calendar).
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = month as u64;
    let d = day as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe as i64 - 719_468;
    if days < 0 {
        return None;
    }
    Some((days as u64) * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// Validates that a cached translated-audio URL is plain HTTPS with no userinfo
/// and has not passed (or nearly reached) any recognizable query expiry timestamp.
///
/// Returns:
/// - `None` if the URL is invalid or expired (within `URL_EXPIRY_SKEW`).
/// - `Some(Some(remaining))` if valid with an explicit remaining lifetime (already minus skew).
/// - `Some(None)` if valid with no recognizable expiry parameter.
pub(crate) fn validate_cached_audio_url(url: &str, now_unix: u64) -> Option<Option<Duration>> {
    let parsed = Url::parse(url).ok()?;
    if parsed.scheme() != "https"
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return None;
    }

    let mut expiry_unix: Option<u64> = None;
    let mut amz_date: Option<u64> = None;
    let mut amz_expires: Option<u64> = None;

    for (k, v) in parsed.query_pairs() {
        let key = k.to_ascii_lowercase();
        match key.as_str() {
            "exp" | "expires" | "e" => {
                if let Ok(ts) = v.trim().parse::<u64>()
                    && ts > 1_000_000_000
                {
                    expiry_unix = Some(expiry_unix.map_or(ts, |prev| prev.min(ts)));
                }
            }
            "x-amz-date" => {
                amz_date = parse_amz_date_unix_secs(&v);
            }
            "x-amz-expires" => {
                amz_expires = v.trim().parse::<u64>().ok();
            }
            _ => {}
        }
    }

    if let (Some(date), Some(ttl)) = (amz_date, amz_expires) {
        let ts = date.saturating_add(ttl);
        expiry_unix = Some(expiry_unix.map_or(ts, |prev| prev.min(ts)));
    }

    if let Some(exp) = expiry_unix {
        let skew = URL_EXPIRY_SKEW.as_secs();
        if exp <= now_unix.saturating_add(skew) {
            return None;
        }
        return Some(Some(Duration::from_secs(exp - now_unix - skew)));
    }

    Some(None)
}

impl TranslationCache {
    #[cfg(test)]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn get_or_translate<F>(
        &self,
        request: &TranslationRequest,
        cancel: &AtomicBool,
        fetch: F,
    ) -> Result<TranslationAudio>
    where
        F: FnOnce(&TranslationRequest, &AtomicBool) -> Result<TranslationAudio>,
    {
        self.get_or_translate_with(
            request,
            cancel,
            Instant::now,
            now_unix_secs,
            |url| crate::api::http::probe_audio_url_accessible_cancellable(url, cancel),
            fetch,
        )
    }

    pub(crate) fn get_or_translate_with<Now, NowUnix, Validate, Fetch>(
        &self,
        request: &TranslationRequest,
        cancel: &AtomicBool,
        now_fn: Now,
        now_unix_fn: NowUnix,
        validate_url: Validate,
        fetch: Fetch,
    ) -> Result<TranslationAudio>
    where
        Now: Fn() -> Instant,
        NowUnix: Fn() -> u64,
        Validate: Fn(&str) -> bool,
        Fetch: FnOnce(&TranslationRequest, &AtomicBool) -> Result<TranslationAudio>,
    {
        let key = TranslationCacheKey::from_request(request);
        let mut fetch = Some(fetch);

        loop {
            if cancel.load(Ordering::SeqCst) {
                bail!("cancelled");
            }

            let candidate = {
                let mut state = self
                    .state
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let now = now_fn();
                state.entries.retain(|_, entry| entry.expires_at > now);

                if let Some(entry) = state.entries.get(&key) {
                    if validate_cached_audio_url(&entry.audio.audio_url, now_unix_fn()).is_some() {
                        Some((entry.audio.clone(), state.live_epoch))
                    } else {
                        state.entries.remove(&key);
                        None
                    }
                } else {
                    None
                }
            };

            if let Some((audio, probe_live_epoch)) = candidate {
                // Validate cached audio liveness outside the cache lock.
                let ok = validate_url(&audio.audio_url);
                if cancel.load(Ordering::SeqCst) {
                    bail!("cancelled");
                }
                if ok {
                    if audio.used_lively_voice {
                        let state = self
                            .state
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        if state.live_epoch != probe_live_epoch {
                            drop(state);
                            continue;
                        }
                    }
                    return Ok(audio);
                }
                let mut state = self
                    .state
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if state
                    .entries
                    .get(&key)
                    .is_some_and(|e| e.audio.audio_url == audio.audio_url)
                {
                    state.entries.remove(&key);
                }
            }

            enum Role {
                Probe(TranslationAudio, u64),
                Leader(Arc<InFlight>, u64),
                Follower(Arc<InFlight>),
            }

            let role = {
                let mut state = self
                    .state
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let now = now_fn();
                state.entries.retain(|_, entry| entry.expires_at > now);
                if let Some(entry) = state.entries.get(&key) {
                    if validate_cached_audio_url(&entry.audio.audio_url, now_unix_fn()).is_some() {
                        // Another leader finished while we were probing/re-acquiring the lock;
                        // still run liveness validation outside the lock before returning it.
                        Role::Probe(entry.audio.clone(), state.live_epoch)
                    } else {
                        state.entries.remove(&key);
                        if let Some(existing) = state.in_flight.get(&key) {
                            Role::Follower(existing.clone())
                        } else {
                            let flight = Arc::new(InFlight::new());
                            state.in_flight.insert(key.clone(), flight.clone());
                            Role::Leader(flight, state.live_epoch)
                        }
                    }
                } else if let Some(existing) = state.in_flight.get(&key) {
                    Role::Follower(existing.clone())
                } else {
                    let flight = Arc::new(InFlight::new());
                    state.in_flight.insert(key.clone(), flight.clone());
                    Role::Leader(flight, state.live_epoch)
                }
            };

            match role {
                Role::Probe(audio, probe_live_epoch) => {
                    let ok = validate_url(&audio.audio_url);
                    if cancel.load(Ordering::SeqCst) {
                        bail!("cancelled");
                    }
                    if ok {
                        if audio.used_lively_voice {
                            let state = self
                                .state
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner());
                            if state.live_epoch != probe_live_epoch {
                                drop(state);
                                continue;
                            }
                        }
                        return Ok(audio);
                    }
                    let mut state = self
                        .state
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    if state
                        .entries
                        .get(&key)
                        .is_some_and(|e| e.audio.audio_url == audio.audio_url)
                    {
                        state.entries.remove(&key);
                    }
                    continue;
                }
                Role::Follower(flight) => {
                    let mut guard = flight
                        .state
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    loop {
                        if cancel.load(Ordering::SeqCst) {
                            bail!("cancelled");
                        }
                        match &*guard {
                            InFlightOutcome::Running => {
                                let (next, _) = flight
                                    .cv
                                    .wait_timeout(guard, FOLLOWER_WAIT_POLL)
                                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                                guard = next;
                            }
                            InFlightOutcome::Finished(Ok(audio)) => return Ok(audio.clone()),
                            InFlightOutcome::Finished(Err(msg)) => {
                                if msg == "cancelled" {
                                    // Leader was cancelled while this follower is still active;
                                    // retry loop to check cache or become the new leader.
                                    break;
                                }
                                return Err(anyhow!("{msg}"));
                            }
                        }
                    }
                }
                Role::Leader(flight, start_live_epoch) => {
                    let mut guard = InFlightGuard {
                        cache: self,
                        key: key.clone(),
                        in_flight: flight,
                        finished: false,
                    };
                    let Some(run_fetch) = fetch.take() else {
                        let msg = "VOT translation leader lost fetch closure".to_owned();
                        guard.finish(Err(msg.clone()));
                        return Err(anyhow!("{msg}"));
                    };
                    let result = run_fetch(request, cancel);
                    match result {
                        Ok(audio) => {
                            let now = now_fn();
                            let now_unix = now_unix_fn();
                            // Lock order is strictly CacheState -> InFlight::state.
                            // Checking live_epoch, inserting into entries, removing from in_flight,
                            // and publishing the InFlight outcome all happen under CacheState so
                            // invalidate_live_voices() cannot interleave between validation and
                            // follower publication.
                            let mut state = self
                                .state
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner());
                            let invalidated_live =
                                audio.used_lively_voice && state.live_epoch != start_live_epoch;
                            if !invalidated_live
                                && let Some(url_remaining) =
                                    validate_cached_audio_url(&audio.audio_url, now_unix)
                            {
                                let effective_ttl =
                                    url_remaining.map_or(CACHE_TTL, |rem| rem.min(CACHE_TTL));
                                if let Some(expires_at) = now.checked_add(effective_ttl) {
                                    let store_key = key.with_voice_mode(audio.used_lively_voice);
                                    state.entries.retain(|_, entry| entry.expires_at > now);
                                    while state.entries.len() >= MAX_CACHE_ENTRIES
                                        && !state.entries.contains_key(&store_key)
                                    {
                                        let oldest_key = state
                                            .entries
                                            .iter()
                                            .min_by_key(|(_, entry)| entry.created_at)
                                            .map(|(k, _)| k.clone());
                                        if let Some(oldest_key) = oldest_key {
                                            state.entries.remove(&oldest_key);
                                        } else {
                                            break;
                                        }
                                    }
                                    state.entries.insert(
                                        store_key,
                                        CachedTranslation {
                                            audio: audio.clone(),
                                            created_at: now,
                                            expires_at,
                                        },
                                    );
                                }
                            }
                            if let Some(current) = state.in_flight.get(&guard.key)
                                && Arc::ptr_eq(current, &guard.in_flight)
                            {
                                state.in_flight.remove(&guard.key);
                            }
                            guard.finished = true;
                            if invalidated_live {
                                guard.in_flight.finish(Err("cancelled".into()));
                                drop(state);
                                bail!("cancelled");
                            }
                            guard.in_flight.finish(Ok(audio.clone()));
                            drop(state);
                            return Ok(audio);
                        }
                        Err(err) => {
                            let msg = err.to_string();
                            guard.finish(Err(msg));
                            return Err(err);
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn invalidate(&self, request: &TranslationRequest) {
        let key = TranslationCacheKey::from_request(request);
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.entries.remove(&key.with_voice_mode(false));
        state.entries.remove(&key.with_voice_mode(true));
    }

    pub(crate) fn invalidate_live_voices(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.live_epoch = state.live_epoch.wrapping_add(1);
        state.entries.retain(|key, _| !key.use_lively_voice);
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .entries
            .len()
    }
}

pub(crate) fn shared_cache() -> &'static TranslationCache {
    static CACHE: OnceLock<TranslationCache> = OnceLock::new();
    CACHE.get_or_init(TranslationCache::default)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc;
    use std::thread;

    fn req(video_id: &str, source: Option<&str>, target: &str, live: bool) -> TranslationRequest {
        TranslationRequest {
            video_id: video_id.into(),
            video_url: format!("https://www.youtube.com/watch?v={video_id}"),
            duration_secs: 120,
            source_language: source.map(str::to_owned),
            target_language: target.into(),
            use_lively_voice: live,
            video_title: "Fixture".into(),
        }
    }

    fn audio(url: &str, live: bool) -> TranslationAudio {
        TranslationAudio {
            audio_url: url.into(),
            used_lively_voice: live,
        }
    }

    #[test]
    fn cache_key_differentiates_video_source_target_and_voice_mode() {
        let k_base =
            TranslationCacheKey::from_request(&req("abcDEF12345", Some("EN"), "RU", false));
        let k_auto = TranslationCacheKey::from_request(&req("abcDEF12345", None, "ru", false));
        let k_auto_str =
            TranslationCacheKey::from_request(&req("abcDEF12345", Some("auto"), "ru", false));
        let k_case_id =
            TranslationCacheKey::from_request(&req("ABCDEF12345", Some("en"), "ru", false));
        let k_target =
            TranslationCacheKey::from_request(&req("abcDEF12345", Some("en"), "es", false));
        let k_live = TranslationCacheKey::from_request(&req("abcDEF12345", Some("en"), "ru", true));

        assert_eq!(k_auto, k_auto_str);
        assert_ne!(k_base, k_auto);
        assert_ne!(k_base, k_case_id);
        assert_ne!(k_base, k_target);
        assert_ne!(k_base, k_live);
    }

    #[test]
    fn cache_hits_within_ttl_and_expires_after_30_minutes() {
        let cache = TranslationCache::new();
        let cancel = AtomicBool::new(false);
        let request = req("vid1", Some("en"), "ru", false);
        let clock = Mutex::new(Instant::now());
        let calls = AtomicUsize::new(0);

        let r1 = cache
            .get_or_translate_with(
                &request,
                &cancel,
                || *clock.lock().unwrap(),
                || 1_800_000_000,
                |_| true,
                |_, _| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(audio("https://example.invalid/a.mp3", false))
                },
            )
            .unwrap();
        assert_eq!(r1.audio_url, "https://example.invalid/a.mp3");
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // Advance to just before 30-minute TTL -> cache hit.
        *clock.lock().unwrap() += CACHE_TTL - Duration::from_secs(1);
        let r2 = cache
            .get_or_translate_with(
                &request,
                &cancel,
                || *clock.lock().unwrap(),
                || 1_800_000_000,
                |_| true,
                |_, _| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(audio("https://example.invalid/b.mp3", false))
                },
            )
            .unwrap();
        assert_eq!(r2.audio_url, "https://example.invalid/a.mp3");
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // Advance past 30-minute TTL -> cache expired, refetches.
        *clock.lock().unwrap() += Duration::from_secs(2);
        let r3 = cache
            .get_or_translate_with(
                &request,
                &cancel,
                || *clock.lock().unwrap(),
                || 1_800_000_000,
                |_| true,
                |_, _| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(audio("https://example.invalid/c.mp3", false))
                },
            )
            .unwrap();
        assert_eq!(r3.audio_url, "https://example.invalid/c.mp3");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn cache_evicts_entry_when_embedded_url_expiry_elapses() {
        let cache = TranslationCache::new();
        let cancel = AtomicBool::new(false);
        let request = req("vid-exp", Some("en"), "ru", false);
        let now_unix = Mutex::new(1_800_000_000u64);
        let exp = 1_800_000_120u64;
        let url_with_exp = format!("https://example.invalid/audio.mp3?exp={exp}");
        let calls = AtomicUsize::new(0);

        cache
            .get_or_translate_with(
                &request,
                &cancel,
                Instant::now,
                || *now_unix.lock().unwrap(),
                |_| true,
                |_, _| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(audio(&url_with_exp, false))
                },
            )
            .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // Move within expiry skew window -> rejected and refetched.
        *now_unix.lock().unwrap() = exp - 10;
        let r2 = cache
            .get_or_translate_with(
                &request,
                &cancel,
                Instant::now,
                || *now_unix.lock().unwrap(),
                |_| true,
                |_, _| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(audio("https://example.invalid/refreshed.mp3", false))
                },
            )
            .unwrap();
        assert_eq!(r2.audio_url, "https://example.invalid/refreshed.mp3");
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        // Verify X-Amz-Date + X-Amz-Expires parsing.
        assert_eq!(
            parse_amz_date_unix_secs("20260101T000000Z"),
            Some(1_767_225_600)
        );
        assert!(
            validate_cached_audio_url(
                "https://example.invalid/a.mp3?X-Amz-Date=20260101T000000Z&X-Amz-Expires=60",
                1_767_225_650
            )
            .is_none()
        );
        assert!(
            validate_cached_audio_url(
                "https://example.invalid/a.mp3?X-Amz-Date=20260101T000000Z&X-Amz-Expires=300",
                1_767_225_610
            )
            .is_some()
        );
    }

    #[test]
    fn cache_never_stores_failed_cancelled_or_invalid_audio_results() {
        let cache = TranslationCache::new();
        let request = req("vid-err", Some("en"), "ru", false);

        let err = cache.get_or_translate_with(
            &request,
            &AtomicBool::new(false),
            Instant::now,
            || 1_800_000_000,
            |_| true,
            |_, _| bail!("provider failed"),
        );
        assert!(err.is_err());
        assert_eq!(cache.len(), 0);

        let cancelled = cache.get_or_translate_with(
            &request,
            &AtomicBool::new(true),
            Instant::now,
            || 1_800_000_000,
            |_| true,
            |_, _| panic!("should not run"),
        );
        assert_eq!(cancelled.unwrap_err().to_string(), "cancelled");
        assert_eq!(cache.len(), 0);

        // Invalid non-HTTPS audio URL must not be cached.
        let _ = cache
            .get_or_translate_with(
                &request,
                &AtomicBool::new(false),
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| Ok(audio("http://example.invalid/insecure.mp3", false)),
            )
            .unwrap();
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn cache_evicts_inaccessible_audio_url_and_refetches() {
        let cache = TranslationCache::new();
        let cancel = AtomicBool::new(false);
        let request = req("vid-dead", Some("en"), "ru", false);
        let calls = AtomicUsize::new(0);

        cache
            .get_or_translate_with(
                &request,
                &cancel,
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(audio("https://example.invalid/stale.mp3", false))
                },
            )
            .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        let refreshed = cache
            .get_or_translate_with(
                &request,
                &cancel,
                Instant::now,
                || 1_800_000_000,
                |url| !url.ends_with("stale.mp3"),
                |_, _| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(audio("https://example.invalid/fresh.mp3", false))
                },
            )
            .unwrap();
        assert_eq!(refreshed.audio_url, "https://example.invalid/fresh.mp3");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn concurrent_duplicate_requests_share_one_provider_job() {
        let cache = Arc::new(TranslationCache::new());
        let calls = Arc::new(AtomicUsize::new(0));
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let release_rx = Arc::new(Mutex::new(release_rx));

        let c1 = cache.clone();
        let calls1 = calls.clone();
        let rel = release_rx.clone();
        let t1 = thread::spawn(move || {
            c1.get_or_translate_with(
                &req("same", Some("en"), "ru", false),
                &AtomicBool::new(false),
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| {
                    calls1.fetch_add(1, Ordering::SeqCst);
                    entered_tx.send(()).unwrap();
                    rel.lock().unwrap().recv().unwrap();
                    Ok(audio("https://example.invalid/shared.mp3", false))
                },
            )
        });

        entered_rx.recv().unwrap();

        let c2 = cache.clone();
        let calls2 = calls.clone();
        let t2 = thread::spawn(move || {
            c2.get_or_translate_with(
                &req("same", Some("en"), "ru", false),
                &AtomicBool::new(false),
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| {
                    calls2.fetch_add(1, Ordering::SeqCst);
                    Ok(audio("https://example.invalid/duplicate.mp3", false))
                },
            )
        });

        thread::sleep(Duration::from_millis(40));
        release_tx.send(()).unwrap();

        let r1 = t1.join().unwrap().unwrap();
        let r2 = t2.join().unwrap().unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(r1.audio_url, "https://example.invalid/shared.mp3");
        assert_eq!(r2.audio_url, "https://example.invalid/shared.mp3");
    }

    #[test]
    fn concurrent_requests_for_different_keys_do_not_block_each_other() {
        let cache = Arc::new(TranslationCache::new());
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let release_rx = Arc::new(Mutex::new(release_rx));

        let c1 = cache.clone();
        let rel = release_rx.clone();
        let t1 = thread::spawn(move || {
            c1.get_or_translate_with(
                &req("vid-a", Some("en"), "ru", false),
                &AtomicBool::new(false),
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| {
                    entered_tx.send(()).unwrap();
                    rel.lock().unwrap().recv().unwrap();
                    Ok(audio("https://example.invalid/a.mp3", false))
                },
            )
        });

        entered_rx.recv().unwrap();

        let r2 = cache
            .get_or_translate_with(
                &req("vid-b", Some("en"), "ru", false),
                &AtomicBool::new(false),
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| Ok(audio("https://example.invalid/b.mp3", false)),
            )
            .unwrap();
        assert_eq!(r2.audio_url, "https://example.invalid/b.mp3");

        release_tx.send(()).unwrap();
        let r1 = t1.join().unwrap().unwrap();
        assert_eq!(r1.audio_url, "https://example.invalid/a.mp3");
    }

    #[test]
    fn leader_cancellation_allows_active_follower_to_take_over() {
        let cache = Arc::new(TranslationCache::new());
        let (entered_tx, entered_rx) = mpsc::channel();
        let (cancel_tx, cancel_rx) = mpsc::channel();
        let cancel_rx = Arc::new(Mutex::new(cancel_rx));

        let c1 = cache.clone();
        let crx = cancel_rx.clone();
        let t1 = thread::spawn(move || {
            c1.get_or_translate_with(
                &req("vid-takeover", Some("en"), "ru", false),
                &AtomicBool::new(false),
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| {
                    entered_tx.send(()).unwrap();
                    crx.lock().unwrap().recv().unwrap();
                    bail!("cancelled")
                },
            )
        });

        entered_rx.recv().unwrap();

        let c2 = cache.clone();
        let t2 = thread::spawn(move || {
            c2.get_or_translate_with(
                &req("vid-takeover", Some("en"), "ru", false),
                &AtomicBool::new(false),
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| Ok(audio("https://example.invalid/takeover.mp3", false)),
            )
        });

        thread::sleep(Duration::from_millis(40));
        cancel_tx.send(()).unwrap();

        assert_eq!(t1.join().unwrap().unwrap_err().to_string(), "cancelled");
        let r2 = t2.join().unwrap().unwrap();
        assert_eq!(r2.audio_url, "https://example.invalid/takeover.mp3");
    }

    #[test]
    fn follower_cancellation_exits_early_without_cancelling_leader() {
        let cache = Arc::new(TranslationCache::new());
        let leader_cancel = Arc::new(AtomicBool::new(false));
        let follower_cancel = Arc::new(AtomicBool::new(false));
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let release_rx = Arc::new(Mutex::new(release_rx));

        let c1 = cache.clone();
        let lc = leader_cancel.clone();
        let rel = release_rx.clone();
        let t1 = thread::spawn(move || {
            c1.get_or_translate_with(
                &req("vid-follow", Some("en"), "ru", false),
                &lc,
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, c| {
                    entered_tx.send(()).unwrap();
                    rel.lock().unwrap().recv().unwrap();
                    if c.load(Ordering::SeqCst) {
                        bail!("cancelled");
                    }
                    Ok(audio("https://example.invalid/leader.mp3", false))
                },
            )
        });

        entered_rx.recv().unwrap();

        let c2 = cache.clone();
        let fc = follower_cancel.clone();
        let t2 = thread::spawn(move || {
            c2.get_or_translate_with(
                &req("vid-follow", Some("en"), "ru", false),
                &fc,
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| panic!("follower should not fetch"),
            )
        });

        thread::sleep(Duration::from_millis(30));
        follower_cancel.store(true, Ordering::SeqCst);
        assert_eq!(t2.join().unwrap().unwrap_err().to_string(), "cancelled");
        assert!(!leader_cancel.load(Ordering::SeqCst));

        release_tx.send(()).unwrap();
        let r1 = t1.join().unwrap().unwrap();
        assert_eq!(r1.audio_url, "https://example.invalid/leader.mp3");
    }

    #[test]
    fn live_voice_fallback_caches_under_standard_voice_key_only() {
        let cache = TranslationCache::new();
        let cancel = AtomicBool::new(false);
        let live_req = req("vid-fb", Some("en"), "ru", true);
        let std_req = req("vid-fb", Some("en"), "ru", false);
        let calls = AtomicUsize::new(0);

        let r1 = cache
            .get_or_translate_with(
                &live_req,
                &cancel,
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(audio("https://example.invalid/std.mp3", false))
                },
            )
            .unwrap();
        assert!(!r1.used_lively_voice);
        assert_eq!(cache.len(), 1);

        // Standard request hits the cached fallback entry.
        let r_std = cache
            .get_or_translate_with(
                &std_req,
                &cancel,
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| panic!("standard request should hit cache"),
            )
            .unwrap();
        assert_eq!(r_std.audio_url, "https://example.invalid/std.mp3");

        // Live request misses so a future live-voice attempt is not shadowed by standard audio.
        let r_live = cache
            .get_or_translate_with(
                &live_req,
                &cancel,
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(audio("https://example.invalid/live.mp3", true))
                },
            )
            .unwrap();
        assert!(r_live.used_lively_voice);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn invalidate_and_invalidate_live_voices_evict_expected_entries() {
        let cache = TranslationCache::new();
        let cancel = AtomicBool::new(false);
        let std_req = req("vid-inv", Some("en"), "ru", false);
        let live_req = req("vid-inv", Some("en"), "ru", true);

        cache
            .get_or_translate_with(
                &std_req,
                &cancel,
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| Ok(audio("https://example.invalid/std.mp3", false)),
            )
            .unwrap();
        cache
            .get_or_translate_with(
                &live_req,
                &cancel,
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| Ok(audio("https://example.invalid/live.mp3", true)),
            )
            .unwrap();
        assert_eq!(cache.len(), 2);

        cache.invalidate_live_voices();
        assert_eq!(cache.len(), 1);

        // Standard entry survives live-voice invalidation.
        let hit = cache
            .get_or_translate_with(
                &std_req,
                &cancel,
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| panic!("standard entry must remain cached"),
            )
            .unwrap();
        assert_eq!(hit.audio_url, "https://example.invalid/std.mp3");

        cache.invalidate(&std_req);
        assert_eq!(cache.len(), 0);
    }

    #[test]
    fn parse_amz_date_validates_gregorian_calendar_and_leap_years() {
        // Valid leap day and normal dates.
        assert!(parse_amz_date_unix_secs("20240229T000000Z").is_some());
        assert!(parse_amz_date_unix_secs("20000229T123456Z").is_some());
        assert!(parse_amz_date_unix_secs("20260228T235959Z").is_some());
        assert!(parse_amz_date_unix_secs("20260430T000000Z").is_some());

        // Invalid calendar dates.
        assert!(parse_amz_date_unix_secs("20260231T000000Z").is_none());
        assert!(parse_amz_date_unix_secs("20250229T000000Z").is_none());
        assert!(parse_amz_date_unix_secs("21000229T000000Z").is_none());
        assert!(parse_amz_date_unix_secs("20260431T000000Z").is_none());
        assert!(parse_amz_date_unix_secs("20260015T000000Z").is_none());
        assert!(parse_amz_date_unix_secs("20261301T000000Z").is_none());
        assert!(parse_amz_date_unix_secs("20260100T000000Z").is_none());
    }

    #[test]
    fn invalidate_live_voices_during_inflight_prevents_stale_cache_and_follower_result() {
        let cache = Arc::new(TranslationCache::new());
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let release_rx = Arc::new(Mutex::new(release_rx));

        let c1 = cache.clone();
        let rel = release_rx.clone();
        let t1 = thread::spawn(move || {
            c1.get_or_translate_with(
                &req("vid-epoch", Some("en"), "ru", true),
                &AtomicBool::new(false),
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| {
                    entered_tx.send(()).unwrap();
                    rel.lock().unwrap().recv().unwrap();
                    Ok(audio("https://example.invalid/stale-live.mp3", true))
                },
            )
        });

        entered_rx.recv().unwrap();
        let c2 = cache.clone();
        let t2 = thread::spawn(move || {
            c2.get_or_translate_with(
                &req("vid-epoch", Some("en"), "ru", true),
                &AtomicBool::new(false),
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| Ok(audio("https://example.invalid/fresh-live.mp3", true)),
            )
        });

        thread::sleep(Duration::from_millis(30));
        cache.invalidate_live_voices();
        release_tx.send(()).unwrap();

        // Stale leader must not return or cache the invalidated live result.
        assert_eq!(t1.join().unwrap().unwrap_err().to_string(), "cancelled");
        // Follower retries after invalidation and gets the fresh live result.
        let r2 = t2.join().unwrap().unwrap();
        assert_eq!(r2.audio_url, "https://example.invalid/fresh-live.mp3");
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn cancellation_during_cache_hit_probe_exits_promptly_and_preserves_entry() {
        let cache = TranslationCache::new();
        let request = req("vid-probe-cancel", Some("en"), "ru", false);

        cache
            .get_or_translate_with(
                &request,
                &AtomicBool::new(false),
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| Ok(audio("https://example.invalid/cached.mp3", false)),
            )
            .unwrap();

        let cancel = AtomicBool::new(false);
        let res = cache.get_or_translate_with(
            &request,
            &cancel,
            Instant::now,
            || 1_800_000_000,
            |_| {
                cancel.store(true, Ordering::SeqCst);
                false
            },
            |_, _| panic!("must not refetch after cancellation"),
        );
        assert_eq!(res.unwrap_err().to_string(), "cancelled");
        assert_eq!(cache.len(), 1);

        // Subsequent non-cancelled request still succeeds.
        let ok = cache
            .get_or_translate_with(
                &request,
                &AtomicBool::new(false),
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| panic!("should hit preserved cache entry"),
            )
            .unwrap();
        assert_eq!(ok.audio_url, "https://example.invalid/cached.mp3");
    }

    #[test]
    fn live_invalidation_during_cache_hit_probe_refetches() {
        let cache = TranslationCache::new();
        let request = req("vid-probe-inv", Some("en"), "ru", true);

        cache
            .get_or_translate_with(
                &request,
                &AtomicBool::new(false),
                Instant::now,
                || 1_800_000_000,
                |_| true,
                |_, _| Ok(audio("https://example.invalid/old-live.mp3", true)),
            )
            .unwrap();

        let probed = AtomicBool::new(false);
        let res = cache
            .get_or_translate_with(
                &request,
                &AtomicBool::new(false),
                Instant::now,
                || 1_800_000_000,
                |url| {
                    if url.ends_with("old-live.mp3") && !probed.swap(true, Ordering::SeqCst) {
                        cache.invalidate_live_voices();
                    }
                    true
                },
                |_, _| Ok(audio("https://example.invalid/new-live.mp3", true)),
            )
            .unwrap();
        assert_eq!(res.audio_url, "https://example.invalid/new-live.mp3");
    }
}
