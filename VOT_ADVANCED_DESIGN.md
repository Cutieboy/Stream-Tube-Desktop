# Advanced Yandex VOT Design: Server Cache Preflight & Partial Playback

- **Repository:** `Cutieboy/Stream-Tube-Desktop`
- **Branch:** `integration/upstream-1.0.7`
- **Baseline:** `5fdf45a3bcb038e830b0371f5bcc50c96e76d8db` (upstream `v1.2.5`)
- **Latest upstream stable tag checked:** `v1.2.5` (no newer stable release available)
- **Date:** 2027-01-01
- **Phase:** Read-only design (no source code changes)

---

## 1. Reference Architecture Comparison

| Area | Morphe (`MorpheApp/morphe-patches` PR #7142) | Stream-Tube-Desktop (Current) |
|---|---|---|
| **Server availability preflight** | Queries `/video-translation/cache` before starting a new translation | Calls `/video-translation/translate` directly; uses local 30-min in-memory cache (`src/vot/cache.rs`) |
| **Source audio acquisition** | `SourceAudio.java`: picks smallest **original** audio track (skipping dubs and stable-volume tracks) from Innertube adaptive formats via `StreamingDataRequest` | `YtDlpAudioStream` (`src/vot/audio.rs`): spawns `yt-dlp` on `AUDIO_REQUESTED` with `-f ba[language^=...] -S lang,+size,+br` |
| **Partial playback (`status = 5`)** | `TranslatedTrack.java` extends Android `MediaDataSource`: opens Range `0..HEAD_BYTES`, parses `Mp3Layout` + `Content-Range` total bytes, downloads 256 KiB pages on demand (max 12 LRU pages), replaces with complete track later | `provider.rs` recognizes `PART_CONTENT` (`status = 5`) with `remaining_time >= 1` as `ProviderReply::Partial`, but `translate_video_with_audio` keeps polling until `Ready` before returning audio to `mpv` |
| **Audio mixing** | Separate Android `MediaPlayer` + original ducking | Single `libmpv` instance with external audio track (`audio-add`) + `lavfi-complex` Smart Mix (`src/player/vot_mixer.rs`) |

---

## 2. Phase 2 Design: Server-Side Cache Preflight (`/video-translation/cache`)

### Current Protocol Gap
`src/vot/proto.rs` and `src/vot/provider.rs` currently define only:
- `/session/create` (`SessionRequest` / `SessionResponse`)
- `/video-translation/translate` (`TranslationRequest` / `TranslationResponse`)
- `/video-translation/audio` (`AudioRequest` / `AudioResponse`)

There is **no** `/video-translation/cache` endpoint or message codec yet.

### Proposed Behavior
1. Keep our **local 30-minute in-memory cache** (`src/vot/cache.rs`) as L1 cache (zero Yandex API call on hit).
2. On L1 miss, optionally query `/video-translation/cache` (L2 server preflight) with the same signed `Vtrans-Signature` / `Sec-Vtrans-Sk` / `Sec-Vtrans-Token` headers (and `Authorization: OAuth <token>` **only** for Live Voices, never Standard Voices):
   - **Completed Standard / Live translation available:** validate HTTPS URL, store in L1 cache under the **actual** voice mode key (`used_lively_voice`), and return immediately without spawning `yt-dlp` or uploading chunks.
   - **Not available / in-progress / unsupported:** proceed directly to `/video-translation/translate` (do **not** treat an in-progress translation as completed).
   - **Transport/decode error on preflight:** fail soft to `/video-translation/translate` so preflight never breaks existing translation.
3. Preserve Live-to-Standard fallback independently for Live and Standard requests.
4. Never cache failed, incomplete, or expired entries.

### Required Protocol Verification Before Coding
- Confirm the exact protobuf request/response field numbers for `/video-translation/cache` against `vot.js` / `voice-over-translation` (do not guess field tags).
- Confirm whether Yandex returns separate Standard vs. Live cache entries in the same response or via `use_lively_voice`.

### Proposed File Changes (Minimal)
- `src/vot/proto.rs`: add `CacheRequest` / `CacheResponse` codec + offline wire-format unit tests.
- `src/vot/provider.rs`: add `check_translation_cache()` on `YandexVotClient` + deterministic availability matrix tests.

---

## 3. Phase 3 Design: Partial Translation Playback (`PART_CONTENT` / status 5)

### How Morphe Implements It (`TranslatedTrack.java`)
- Opens the Yandex translated audio URL with `Range: bytes=0-16383` and `Accept-Encoding: identity`.
- Parses `Content-Range: bytes 0-16383/<total>` to get `trackBytes`.
- Parses MP3 headers (`Mp3Layout`) to compute `audioOffset` and estimated `durationMs`.
- Streams **256 KiB pages** on demand via HTTP Range with up to 12 LRU-cached pages and 3 retries per page (10s timeout), respecting proxy settings.
- When translation finishes, opens a complete `TranslatedTrack` and replaces the partial reader.

### Desktop `libmpv` Integration Strategy
Our desktop player uses a single `libmpv` instance with `audio-add` + `lavfi-complex` Smart Mix (`src/player/controller.rs`, `src/player/mpv.rs`). Passing a growing partial HTTPS URL directly to `audio-add` is risky because:
- `libavformat` probes and caches the initial file length and seek index at open time.
- A partial MP3 URL does not guarantee identical byte length or URL identity when replaced by the final track.

**Recommended minimal safe approach:**
1. **Do NOT use custom `libmpv` stream callbacks** in v1 (high FFI complexity and crash risk).
2. **Reuse our existing local HTTP proxy (`src/player/proxy.rs`)** to serve the partial MP3 track as a bounded Range-aware local URL (256 KiB page fetching with retries, `Accept-Encoding: identity`, and proxy/IPv4/TLS settings inherited from `src/api/http.rs`).
3. **Track replacement in `controller.rs`:**
   - Emit an intermediate `TranslationUpdate::Partial { audio_url, used_lively_voice }` from the worker while continuing polling in the background.
   - Attach the partial track via the existing `add_external_audio_track_and_wait` + `vot_graph_lock` + `set_translation_mix_graph`.
   - When `Ready` arrives with the final URL:
     - Add the final external track first.
     - Under `vot_graph_lock`, atomically switch `lavfi-complex` from `(original_id, partial_id)` to `(original_id, final_id)`.
     - Remove `partial_id` via `audio-remove` only after the new graph command is accepted.
   - Because video playback is never reloaded, playback position and Smart Mix settings are preserved.
4. **Cancellation & cleanup:**
   - Both partial and final tracks remain bound to `vot_cancel` and `load_serial`.
   - Switching videos, cancelling, or encountering a terminal error tears down whichever track ID(s) are currently owned.
   - If the partial track fails to load in `mpv`, keep polling for the final track rather than aborting the whole translation.

### Regression Risks
- **Audio glitch on swap:** Switching `lavfi-complex` live may produce a brief click or sub-100ms rebuffer.
- **Duplicate track IDs:** Adding `final_id` before removing `partial_id` must strictly track both IDs under `vot_graph_lock` so cancellation cleans up both if interrupted mid-swap.
- **Incomplete partial MP3:** Yandex may return a partial track that grows or changes URL; `Ready` must always replace it.

---

## 4. Minimal Phased Implementation Sequence

1. **Milestone A — `/video-translation/cache` preflight:**
   - Verify exact protobuf schema from `vot.js` / Morphe PR #7142.
   - Implement codec + `check_translation_cache()` + mock status matrix tests.
2. **Milestone B — Partial playback callback plumbing (`src/vot/provider.rs`, `src/vot.rs`):**
   - Add an optional `on_partial` callback to `translate_video_with_audio` while keeping existing blocking callers unchanged.
   - Add mock test verifying `Waiting -> Partial -> Ready` emits partial immediately and completes with final.
3. **Milestone C — Controller track swap (`src/player/controller.rs`):**
   - Track optional `partial_track_id` alongside `vot_track_id` under `vot_graph_lock`.
   - Implement atomic `add(final) -> set_graph(orig, final) -> remove(partial)` with full cleanup on cancel/error.
4. **Milestone D — Live measurement (authorized video `L3YkPyaQCKc` only):**
   - Measure cold-cache vs. server-cache-hit startup latency, time to first partial audio, time to final audio, replacement delay, and A/V sync offset.
