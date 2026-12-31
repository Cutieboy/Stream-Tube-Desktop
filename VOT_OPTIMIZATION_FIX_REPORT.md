# VOT Optimization Fix Report (F-1 through F-5)

- **Repository:** `Cutieboy/Stream-Tube-Desktop`
- **Branch:** `integration/upstream-1.0.7`
- **Baseline:** `a72c373f5ae9faea16227e8e0196f22932dd91a3`
- **Date:** 2026-12-28

## Fixes Implemented

### F-1: HEAD / Range probe (`src/api/http.rs`)
- Added `probe_audio_url_with(cancel, head, get_range)` and `probe_audio_url_accessible_cancellable(url, cancel)`.
- `HEAD` returning `200` or `206` succeeds immediately without a fallback request.
- `HEAD` returning `403`, `405`, or `501` falls back to `GET` with `Range: bytes=0-0` (body is never read).
- Any other `HEAD` status (`404`, `410`, `5xx`, transport error) fails closed as `false` without falling back.
- Added unit test `api::http::tests::probe_audio_url_http_status_matrix`.

### F-2: Live cache invalidation race (`src/vot/cache.rs`)
- Added `live_epoch: u64` to `CacheState`, incremented in `invalidate_live_voices()`.
- Captured `start_live_epoch` when starting a `Role::Leader` flight.
- When a leader returns `Ok(audio)` with `audio.used_lively_voice == true` and `state.live_epoch != start_live_epoch`:
  - The stale Live result is **not** written into the cache.
  - The flight finishes with `Err("cancelled")` so waiting followers do not receive the stale Live result and can retry cleanly.
- Standard Voice entries and Live→Standard fallback (`!audio.used_lively_voice`) remain unaffected.
- Added deterministic concurrency test `vot::cache::tests::invalidate_live_voices_during_inflight_prevents_stale_cache_and_follower_result`.

### F-3: Second cache lookup (`src/vot/cache.rs`)
- Removed the shortcut in `get_or_translate_with` that returned a concurrently inserted cache entry without running liveness validation.
- Introduced `Role::Probe(TranslationAudio)` so the lock is released before calling `validate_url(&audio.audio_url)`. If validation fails, the entry is evicted (if still matching) and the loop continues.

### F-4: Cancellation during URL probing (`src/api/http.rs`, `src/vot/cache.rs`)
- Tightened `PROBE_TIMEOUT` to `3s` per attempt.
- Checked `cancel.load(Ordering::SeqCst)` before `HEAD`, before `GET Range: bytes=0-0`, and immediately after `validate_url`.
- If cancelled during a cache-hit probe, returns `Err("cancelled")` promptly without evicting the preserved cache entry.
- Added unit test `vot::cache::tests::cancellation_during_cache_hit_probe_exits_promptly_and_preserves_entry`.

### F-5: Strict AWS timestamp parsing (`src/vot/cache.rs`)
- Added `is_leap_year(year)` and `days_in_month(year, month)` and validated actual Gregorian calendar dates in `parse_amz_date_unix_secs`.
- Added boundary tests in `vot::cache::tests::parse_amz_date_validates_gregorian_calendar_and_leap_years` (accepts `20240229`, `20000229`, `20260228`, `20260430`; rejects `20260231`, `20250229`, `21000229`, `20260431`, month `00`/`13`, day `00`).

## Changed Files
- `src/api/http.rs`
- `src/vot/cache.rs`
- `VOT_OPTIMIZATION_FIX_REPORT.md`

## Verification Results
- `rustfmt --edition 2024 src/vot/cache.rs`: PASS
- `cargo test --locked --features native-vot api::http::`: **5 passed, 0 failed, 1 ignored**
- `cargo test --locked --features native-vot -- --test-threads=1`: **349 passed, 0 failed, 51 ignored** (19.99s)
- `cargo build --release --locked --features native-vot`: **PASS** (2m 26s)

## Follow-up: Atomic Live Invalidation & Explicit Probe Cancellation Bounds

- **F-2 (`src/vot/cache.rs`):** Enforced strict lock order `CacheState -> InFlight::state`. On leader completion (`Ok(audio)`), epoch validation, cache insertion, `in_flight` removal, and `flight.finish(...)` publication all execute atomically under `CacheState`, so `invalidate_live_voices()` cannot slip between validation and follower publication. Also captured `live_epoch` before cache-hit URL probes and re-checked after the probe so a Live entry invalidated mid-probe is never returned. Added `live_invalidation_during_cache_hit_probe_refetches`.
- **F-4 (`src/api/http.rs`, `src/vot/cache.rs`):** `ureq` v3 synchronous blocking calls do not expose an in-flight abort handle; therefore cancellation is checked before `HEAD`, between `HEAD` and `GET Range: bytes=0-0`, and immediately after `validate_url`. With `PROBE_TIMEOUT = 3s` per attempt, the strict worst-case probe delay when cancelled mid-request is **6s** (3s `HEAD` + 3s `GET Range`). Added deterministic test verifying cancellation between `HEAD 403` and `GET Range` skips `GET`.

## Remaining Risks
- GitHub Actions remains disabled on `Cutieboy/Stream-Tube-Desktop` (HTTP 422 on previous dispatch).
- Real-account Yandex OAuth / Live Voices E2E verification (`L3YkPyaQCKc`) remains unverified.
- Installed app (`D:\Programs\Stream Tube\streamtube.exe`) was not modified.
- Temporary workspace `D:\Temp\Stream-Tube-Desktop-vot-opt` retained pending verification.
