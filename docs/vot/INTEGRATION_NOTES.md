# Native VOT Integration — implementation notes

## 2026-12-27 — Adaptive polling, 30-min in-memory cache, and audio-stream reuse audit

Compared our Native VOT implementation against `sashade8-ship-it/dual-vot-patches`:

### Implemented (Objectives 1 & 2)
- **Adaptive polling (`src/vot/provider.rs`, `src/api/http.rs`):**
  - Default polling interval reduced from 30s to **10s** (`DEFAULT_POLL_INTERVAL`).
  - Adaptive interval clamped to **1–15s** (`MIN_POLL_INTERVAL`..=`MAX_POLL_INTERVAL`) from Yandex `remaining_time`, matching `YandexVotTiming.java`.
  - Respects HTTP `Retry-After` integer seconds (clamped to 1–60s via `MAX_SERVER_RETRY_AFTER`) on waiting/partial responses and transient HTTP `429`/`503`.
  - Caps consecutive transient `429`/`503` retries at 2 (`MAX_CONSECUTIVE_TRANSIENT_RETRIES`) to avoid retry storms; resets counter on any HTTP 200 response.
  - Preserves immediate post-upload polling after `AUDIO_REQUESTED`, Live→Standard fallback, status-7 OAuth clearing, and Live-only `Authorization` header isolation.
- **In-memory translation cache & singleflight deduplication (`src/vot/cache.rs`, `src/vot.rs`, `src/vot/oauth.rs`, `src/player/controller.rs`):**
  - 30-minute TTL (`CACHE_TTL = 1800s`), bounded at 128 entries (evicting expired entries first, then oldest `created_at`).
  - Key: `(video_id [case-sensitive], normalized source_language, lowercased target_language, use_lively_voice)`.
  - Never stores OAuth tokens, signing keys, cookies, or headers; never caches failed, cancelled, non-HTTPS, or expired results.
  - Validates embedded query expiry (`exp`, `expires`, `e`, `X-Amz-Date` + `X-Amz-Expires`) with 30s skew and performs a lightweight `HEAD` (with `Range: bytes=0-0` fallback on 405/501) liveness probe outside the cache lock before returning a cached hit.
  - Per-key singleflight deduplication prevents duplicate concurrent jobs; leader cancellation allows active followers to take over, while follower cancellation exits immediately without cancelling the leader.
  - Live→Standard fallback entries are stored only under `use_lively_voice = false`.
  - `oauth::clear_token()` evicts live-voice cache entries; `mpv_worker.add_external_audio_track_and_wait(...)` failure invalidates the video's cache entries.

### Investigated, NOT changed (Objective 3 — Active YouTube audio stream reuse)
- **Architectural blockers vs. Morphe (`YandexVotAudioDownloader.java` + `YandexVotPlayerMediaTransport.java`):**
  1. Default playback backend (`stream_backend = "auto"` → `visionos` / `ios` in `src/api/streams.rs:156-166, 305-428`) sets `hls_only = true` and calls `info.audio.clear()` (line 411), leaving `StreamInfo.audio` with empty URLs (`mime = "audio/hls"`). No direct byte-addressable audio URL exists on the default path.
  2. Adaptive fallbacks (`android_vr` anonymous URLs cut off after ~1 MB without PO token, `src/api/streams.rs:16-18`; `tv` URLs reject requests for the first few seconds, lines 138-140) are unsafe for direct byte-range reuse without player-level transport hooks.
  3. `libmpv` consumes streams internally via `libavformat` and exposes no reusable compressed audio byte stream.
  4. Active player `pick_formats()` (`src/api/streams.rs:1527`) prefers highest bitrate (`max_by_key`), while VOT uploads lowest bitrate original audio (`-S "lang,+size,+br"`).
- **Measured overhead on authorized video `L3YkPyaQCKc` (314s, `yt-dlp 2026.12.12`):**
  - `yt-dlp --version` cold start: `1,531 ms`.
  - `yt-dlp --simulate` format resolution: `8,077 ms`.
  - VOT smallest audio (`249-20`, Opus 48.6 kbps): `1,905,392` bytes (1 VOT chunk).
  - Player best audio (`251-20`, Opus 106.8 kbps): `4,187,408` bytes (**2.20× larger**).
- **Decision:** Retain `YtDlpAudioStream` for `AUDIO_REQUESTED` rather than adding fragile stream interception or uploading 2.20× larger audio.

## Актуальный checkpoint — 2026-11-29 (upstream 1.0.2 + Native VOT mixer)

- Текущая интеграционная рабочая копия: `D:\Develop\Stream-Tube-Desktop-integration`, ветка `integration/upstream-1.0.2`. Основа — опубликованная ветка форка `feature/native-vot` на `2724297f0b362a5a0796dfea9d40a2a3d2136f72`; upstream `main` — `59fad98695499f17f79081d7250c6b6a15431f63`.
- Upstream v1.0.2 интегрирован в форк; конфликтующие изменения `controller.rs` и `view.rs` разрешены на уровне отдельных hunks, не заменой файлов целиком. В общих ключах локалей приоритет у свежих upstream-переводов; VOT-only ключи сохранены. README сохраняет русскоязычную идентичность форка.
- В `view.rs` исправлена синхронизация парного SliderState при связанном изменении Original/Translation в обе стороны. В `controller.rs` терминальная ошибка VOT очищает transient mixer preview. Добавлен регрессионный тест `terminal_voice_over_error_clears_transient_mixer_preview`.
- Локали: 10 JSON-файлов, 936 ключей в каждом, наборы ключей идентичны.
- Проверки: `cargo test --locked -- --quiet --test-threads=1` — **172 passed, 0 failed, 38 ignored**. Параллельный запуск дал 171/1/38 из-за `ConnectionReset` в `player::proxy::range_prefetch_tests`; изолированный повтор этого теста PASS. `cargo check --locked --no-default-features` PASS. Новый controller regression subset 4/4 PASS. UI mixer tests 2/2 PASS.
- Pinned libmpv DLL совпадает с ожидаемым SHA-256 `88504EE5560942A955405E99DFB5971368E4CF851321F36565BF2A667271DB1B`; runtime test `pinned_libmpv_loads_tracks_builds_mix_and_cleans_up` PASS.
- Release build PASS: `D:\Develop\Stream-Tube-Desktop-integration\target\release\streamtube.exe`, 43,497,984 bytes, SHA-256 `25E8C481AE1B979A349E316C2E8E27253FD44FA0CF0CC53B16A8FD0366BE1BD6`, timestamp 2026-11-29 10:59:53. Isolated GUI smoke test launched the release EXE with the pinned `libmpv-2.dll` and `vulkan-1.dll`, remained alive for 8 seconds, and used a temporary `STREAMTUBE_DATA_DIR`; no user profile data was touched.
- Synthetic sidechain test PASS: local 220 Hz original + 880 Hz translation bursts (1-2, 4-5, 7-8 s), same graph parameters as `build_translation_mix_graph`. Original RMS fell from 0.04418 to 0.01732 during bursts (-8.14 dB), remained unchanged in silence and recovered to baseline after release. No network/user media.
- GitHub fork branch `feature/native-vot` now points to `6456eccf97f1a053348a55f13a319fcee6b5a6a4`; upstream `main` `59fad98695499f17f79081d7250c6b6a15431f63` is integrated (compare: 13 commits ahead, 0 behind). No writes to upstream.
- Installation completed: replaced only `D:\Programs\Stream Tube\streamtube.exe` after full backup to `D:\Programs\_Backups\Stream Tube_2026-11-29_1105`. Old EXE: 41,865,728 bytes, SHA-256 `9034049CA5D11D82D947BE35D50F10279BF847603801574860440D5F447106BE`. New EXE: 43,497,984 bytes, SHA-256 `25E8C481AE1B979A349E316C2E8E27253FD44FA0CF0CC53B16A8FD0366BE1BD6`. Existing pinned `libmpv-2.dll` and Vulkan runtime were preserved; DLL SHA-256 `88504EE5560942A955405E99DFB5971368E4CF851321F36565BF2A667271DB1B`.
- Post-install smoke test: application at the installed path remained running for 8 seconds with isolated `STREAMTUBE_DATA_DIR`, created only a temporary DB, then was closed. No user profile data was modified. Full install and backup hashes were rechecked.
- Remaining user validation: launch the installed app normally and test real video playback, Native VOT translation, linked volume sliders, presets, Smart Ducking, fixed reduction and Audio Booster by listening. Do not claim subjective audio quality verified until this is done.


Status: automatic Russian voice-over is implemented and enabled by default (2026-11-27); live Yandex translation for the user-approved test video completed. Actual mpv loading/mixing of the returned live Yandex URL remains to be confirmed in the desktop app.
Branch: `feature/native-vot`
Fork: [Cutieboy/Stream-Tube-Desktop](https://github.com/Cutieboy/Stream-Tube-Desktop)
Upstream request: [Stream Tube issue #64](https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop/issues/64)

## Repository baseline

- Local clone: `D:\Develop\Stream-Tube-Desktop`; `.git/HEAD` points to `refs/heads/feature/native-vot`.
- Git remotes: origin is the Cutieboy fork; upstream is the Avaneesh-Inamdar repository.
- The fork's `main` and upstream `main` were at the same commit when checked: `bdcab2590e96a15add4bcb8df794f0dc65f88d9b`.
- Working branch tip confirmed through GitHub before local clone: `60ba2443fa0afef9f5a33c4dae80f1ab97edf7e6`.
- Stream Tube is Rust 2024 + GPUI and embeds libmpv through a dynamic FFI wrapper (`src/player/mpv.rs`).
- Playback state, stream loading, audio tracks and volume live mainly in `src/player/controller.rs`; UI in `src/player/view.rs`; settings in `src/ui/pages/settings.rs`; persistence in `src/store.rs`.
- Current player has one libmpv playback graph. No second audio source/mixer abstraction was found in the inspected files.

## VOT source research

Read-only snapshots are in `_work\2026-11-26\voice-over-translation`, `_work\2026-11-26\vot.js`, and `_work\2026-11-26\vot-cli`.

### Core API

- `@vot.js/core` (MIT, version 3.2.5 in the inspected main snapshot) exposes `VOTClient` and a provider abstraction. The default provider is `YandexProvider`.
- The Yandex provider creates a signed session using `/session/create`, then sends a protobuf translation request to `/video-translation/translate`.
- The default shared config sets the API host to `api.browser.yandex.ru`; it also defines `vot-worker.toil.cc` as worker host and `media-proxy.toil.cc` as media proxy. These are VOT defaults, not approved Stream Tube defaults.
- The provider supports a configurable fetch function/options and a configurable provider class, so a native adapter may be possible without embedding the browser extension.

### Audio transfer protocol

- Some new YouTube videos return `AUDIO_REQUESTED`; the translation does not proceed until the client supplies original audio.
- Audio is uploaded with PUT requests to `/video-translation/audio`, with translation ID and chunk metadata.
- The inspected shared config sets `minChunkSize = 5,295,308` bytes.
- VOT CLI streams source audio using yt-dlp, chunks it, uploads the chunks, polls translation status, and then downloads the translated audio URL.
- The browser extension instead uses browser-specific strategies (SABR, WEB_ABR, WEB_MSE_PROXY); those strategies are not automatically portable to a desktop app.
- The API response can be a waiting state or a finished/partial translation state. Polling, timeouts and terminal states must be handled correctly.

### Historical data and privacy research (superseded by explicit user authorization for automatic Yandex processing)

At minimum, a translation request sends the source video URL and language pair; for `AUDIO_REQUESTED`, the original audio is sent to the translation service in chunks. Worker/media-proxy routing may add other recipients. The exact serialized protobuf fields, auth/token requirements and worker routing still need inspection.

Stream Tube's `CONTRIBUTING.md` rejects telemetry/analytics or other data sent to new destinations without acceptance. Therefore:
- disabled by default;
- explicit opt-in before any remote request;
- visible disclosure of endpoint, source URL/audio transfer and any proxy/worker recipients;
- no hard-coded proxy default;
- no hidden telemetry;
- never reuse the VOT extension application layer, which imports telemetry modules.

No live translation request, source URL submission or audio upload has been made.

## Provisional architecture

1. Keep a native Rust provider interface independent of GPUI and libmpv.
2. Model provider status, polling, cancellation and bounded audio buffering explicitly.
3. Reuse Stream Tube's existing yt-dlp/download support if technically suitable; do not add a second downloader until the comparison is complete.
4. Preserve original audio; provide separate translation gain and optional ducking.
5. Reuse the existing captions pipeline where possible.
6. Keep provider credentials and HTTP/protobuf implementation out of the UI/controller.

## Feasibility gates

- [ ] Exact protobuf request fields and auth/session model.
- [ ] VOT worker provider and media-proxy behavior.
- [ ] Direct Yandex API and worker reachability from target regions, especially Russia.
- [ ] Reuse of Stream Tube's yt-dlp path for original audio and chunk upload.
- [ ] Separate translated audio playback, synchronization and seek behavior in libmpv.
- [ ] Explicit user-approved test data transfer.

## Build environment

- Rust 1.98.0 and Cargo 1.98.0 are installed (project requires Rust 1.85+).
- Baseline `cargo check --locked` passed on Windows (exit code 0, 224.95 s, 13 dead-code warnings).
- `third_party\mpv` is absent and `libmpv-2.dll` was not found on PATH. The README requires the DLL for Windows runtime playback.

## Planned sequence

1. Finish protocol/auth/worker/privacy research.
2. Prototype provider and audio transfer with mocks before UI work.
3. Prove separate audio playback and sync on Windows.
4. Add disabled-by-default settings and consent disclosure.
5. Add tests, build and manual playback validation.
6. Only after evidence is complete, ask for permission to push/PR against issue #64.


## 2026-11-26 follow-up research

See the detailed report: [PROTOCOL_AND_PLAYBACK_RESEARCH_2026-11-26.md](PROTOCOL_AND_PLAYBACK_RESEARCH_2026-11-26.md).

Key design update:
- Prefer one libmpv instance: load the returned translation URL as an external audio track (`audio-add`) and mix it with the original track via `lavfi-complex`.
- Track IDs must be read from mpv's `track-list`; the current wrapper does not yet observe/parse that property and ignores command-reply events.
- The audio-add call must not block the GPUI thread. Add async command completion/track-list observation before implementing the UI.
- The FFmpeg equivalent of the proposed mix + sidechain-ducking graph passed an offline synthetic-input test; actual libmpv validation remains blocked by the missing DLL.
- Reuse the existing yt-dlp configuration and cancellation logic, but add a bounded stdout chunk producer for VOT rather than the current file-only download path.

Protocol/privacy update:
- VOT sessions use a per-session secret and HMAC-SHA256 signatures. The optional OAuth token is only used by the Lively Voice path.
- VOTNextWorkerProvider sends signed headers (including the session secret) to the worker via Base64 JSON in `X-VOT-Headers`; the worker is a separate trust boundary.
- Worker hostnames differ between VOT core config and extension README/changelog; keep endpoint configurable.
- Current PC HEAD probes are recorded in the detailed report. They do not validate a real translation request and do not establish direct Russian ISP reachability.

No live translation or audio upload was attempted.


## Offline prototype progress

Added test-only state-machine scaffolding in `src\vot.rs` with a mock provider and five passing unit tests. It validates lifecycle transitions and chunk ordering only; it does not send requests or alter player behavior. Global `cargo fmt --check` currently fails on pre-existing formatting drift across the repository; only the new file was formatted.


## 2026-11-26 — Offline protobuf/HMAC codec milestone

Implemented `src\\vot\\proto.rs`, included only through the test-only `src\\vot.rs` module. It has no production runtime or network side effects.

Implemented wire support from the pinned `vot.js` protobuf schema for:
- Yandex session request encoding and session response decoding;
- video translation request encoding (including optional device ID, repeated translation-help messages, bool/int32/double/string fields);
- video translation response decoding (including optional fields and fixed64 duration);
- audio chunk/single-file upload envelope encoding and audio upload response decoding;
- unknown-field skipping and rejection of malformed/truncated payloads.

Added a generic RFC 2104 HMAC-SHA256 primitive using the existing `sha2` dependency. It accepts caller-supplied key material; no client key, session secret, OAuth token, signed header or credential is embedded in this module or test fixtures. RFC 4231 test case 1 passes.

Verification on 2026-11-26:
- `cargo test --locked vot::`: PASS, 13 passed, 0 failed (8 protocol/HMAC + 5 state-machine tests).
- `cargo check --locked`: PASS, 13 existing project warnings.
- Targeted rustfmt applied to `src\\vot.rs` and `src\\vot\\proto.rs`; repository-wide formatting was not run.
- `git diff --check`: PASS.

Scope limits: no live request, session creation, media upload, worker call, endpoint configuration, HMAC key provisioning, production provider or playback/UI integration. The protobuf tests are based on the pinned source schema and hand-authored wire fixtures; they are not yet an end-to-end compatibility test against Yandex.

Next implementation target: inspect the exact VOT CLI chunk metadata/last-chunk behavior and build a bounded yt-dlp stdout-to-chunk producer that reuses Stream Tube's existing proxy, IPv4, retry and cancellation settings. Keep all uploads disabled.



## 2026-11-26 — Native Yandex adapter and streaming upload milestone

Status supersedes the earlier “offline protocol prototype only” description: a direct Yandex client and end-to-end blocking orchestration now exist behind the opt-in `native-vot` feature. They are mock-tested but not wired into the GPUI UI or called at startup.

### Source files

- `src/vot/proto.rs`: schema-aligned protobuf request/response codec, HMAC-SHA256 and signed-header construction.
- `src/vot/audio.rs`: yt-dlp stdout chunk producer and serial chunk uploader. Uses app yt-dlp path, proxy and IPv4 preference; bounded channel; bounded stderr drain; Windows process-tree cancellation; one-chunk lookahead; 3 attempts with 1.5s delay.
- `src/vot/provider.rs`: injected-transport Yandex client; session cache; translation and audio upload calls; status mapping; active request/translation-ID validation; `translate_video_with_audio` blocking orchestration.
- `src/api/http.rs`: feature/test-gated binary POST/PUT transport helper over the app's shared ureq agent.
- `Cargo.toml` / `src/main.rs`: `native-vot` feature is opt-in; default features remain empty.

### Protocol and configuration

- API default origin: `https://api.browser.yandex.ru`; environment override: `STREAMTUBE_VOT_API_ORIGIN`.
- Required client signing key environment variable: `STREAMTUBE_VOT_CLIENT_KEY`. Value is injected as UTF-8 bytes; no key is embedded or logged.
- Component version: `26.11.1.1124`.
- Direct provider only. No VOT worker, media proxy, or optional OAuth. The worker remains a separate trust boundary and is not used. *(Note: Lively Voice protocol flag and UI toggle were added on 2026-11-29).*
- Translation request fields follow the pinned `vot.js` `encodeTranslationRequest`: firstRequest=true, unknown0=true, unknown2=true, configVersion=2, optional source language (or auto), forceSourceLang=false, wasStream=false, bypassCache=false, useLivelyVoice=false.
- Status handling: FAILED → terminal failure; FINISHED/PART_CONTENT → HTTPS translated audio URL (PART_CONTENT is polled again when remainingTime >= 1); WAITING/LONG_WAITING → bounded poll; AUDIO_REQUESTED → one original-audio chunk upload then immediate translation re-request; SESSION_REQUIRED → explicit failure.
- Audio chunks obey 5,295,308-byte minimum; only the final chunk declares `audioPartsLength`. Chunk IDs are zero-based and file ID is stable for one upload.
- The audio/translation functions are blocking. They must run on a background/blocking executor, not GPUI. No app UI or startup code calls them.

### Test and build result — 2026-11-26

- Default `cargo check --locked`: PASS.
- Opt-in `cargo check --locked --features native-vot`: PASS.
- Targeted rustfmt check for changed Rust files: PASS.
- `cargo test --locked vot::`: PASS, 26 passed, 0 failed.
- `git diff --check`: PASS; only CRLF normalization notices.
- Mock end-to-end path tests session, translation request, `AUDIO_REQUESTED`, audio PUT, repeated translation request and `FINISHED`. This validates the local contract only; no live Yandex interoperability has been established.

### Remaining blockers and guardrails

- No persisted opt-in, settings/UI, endpoint/data disclosure or user-facing cancellation/error status yet.
- No translated audio download/track addition/mixer/sync integration; `libmpv-2.dll` remains missing.
- No actual Yandex, worker or media request has been performed. Do not send test video URL/audio without explicit user approval after disclosure.
- Run full repository `cargo test --locked` and Windows runtime playback validation next. Do not run global `cargo fmt` due unrelated baseline formatting drift.
- No commit, push, PR or upstream modification.



## Full repository test suite — 2026-11-26 follow-up

After the provider/audio implementation, the full `cargo test --locked` suite completed with exit code 0: **104 passed, 0 failed, 24 ignored**. The ignored tests are the repository's network/live/long-running/browser-dependent cases. The focused VOT subset remains 26/26 passing. No external API or media transfer occurred during either test run.



## 2026-11-26 — Final validation and local yt-dlp smoke test

The full final verification command completed with exit code 0:
- Targeted rustfmt check for changed Rust files: PASS.
- Default `cargo check --locked`: PASS.
- Opt-in `cargo check --locked --features native-vot`: PASS.
- Full `cargo test --locked`: **105 passed, 0 failed, 25 ignored**.
- `git diff --check`: PASS (only LF-to-CRLF normalization notices).

Manual Windows smoke test (ignored by default in the suite): the test called `YtDlpAudioStream::spawn_from_app_settings()`, so it used the app-configured downloader path, proxy and IPv4 preference. A public video produced **1 final chunk / 112,596 bytes**. The stream was consumed only in memory; no file was created and no provider/API upload occurred. The first attempted public test ID was unavailable; a second public video worked.

A safe stderr classifier now returns only a small category (bot-check, HTTP 403, format unavailable, private/unavailable, network/DNS/proxy, generic) and suppresses raw yt-dlp diagnostics, which could include a URL or proxy credentials. The classifier has a unit test asserting that credential-like values never escape.

Current test counts: focused `cargo test --locked vot::` = 27 passed, 0 failed, 1 ignored by default (manual network smoke test); full repository suite = 105 passed, 0 failed, 25 ignored. No live Yandex session/request, video URL submission to Yandex, audio upload, or worker call was performed.

## 2026-11-26 — libmpv adapter implementation (unit-tested; engine runtime blocked)

The previous “mpv track/mixer integration not implemented” status is superseded for the **low-level adapter only**.

- \`src/player/mpv.rs\` now observes \`track-list\`, copies node maps into owned \`MpvTrack\` snapshots and marks when the initial snapshot is available.
- Async commands use unique high-bit \`reply_userdata\`; \`MPV_EVENT_COMMAND_REPLY\` resolves only the matching oneshot waiter. Immediate command errors remove waiters; mpv shutdown fails the remaining waiters.
- External audio interface: plain HTTPS validation, \`audio-add\`, wait for ack and new audio track ID, \`audio-remove\` by ID.
- Mix interface: build \`lavfi-complex\` based on real \`[aidN]\` track IDs, normal \`amix\`, optional sidechain ducking, gain validation, clear graph and cleanup translated track.
- Blocking helpers must run off GPUI on a blocking/background executor.

Tests: \`cargo test --locked player::mpv::\` PASS (13/13); default and opt-in feature checks PASS; full \`cargo test --locked\` PASS (116 passed, 0 failed, 25 ignored); \`git diff --check\` PASS.

**Runtime gate:** the correct \`libmpv-2.dll\` is not present in \`third_party\\mpv\`; no real engine playback/command/track-list event/graph activation was exercised. Pause/seek/speed/buffering/reload/stop sync and cleanup remain untested. UI, persistent opt-in, explicit destination/data disclosure, background task ownership and cancellation UI remain unimplemented. No live Yandex request or audio upload occurred.

Next: locate/verify matching libmpv DLL (do not use arbitrary binary); build an isolated runtime harness; test track discovery/add/mix/reset/remove; then implement disabled-by-default GPUI consent integration. Keep VOT feature opt-in and never send source URL/audio without explicit consent.


## 2026-11-26 — Feature-gating and formatting validation correction

The libmpv VOT adapter in src/player/mpv.rs is now guarded by cfg(any(test, feature = native-vot)). In an ordinary default build, the mpv wrapper does not observe track-list, allocate VOT-only track/command state, or expose external-audio/mix methods. Those parts exist only in unit tests or an explicit --features native-vot build. Default cargo check and opt-in cargo check both passed after this gating change.

Formatting note: rustfmt --check on src/player/mpv.rs fails because the original baseline file at HEAD 60ba2443fa0afef9f5a33c4dae80f1ab97edf7e6 already has extensive formatting differences. This was verified by extracting that exact baseline file with git show HEAD:src/player/mpv.rs and running rustfmt --check on the temporary copy. No whole-file rustfmt was applied, to avoid reformatting unrelated pre-existing code. The VOT source files and src/api/http.rs pass targeted rustfmt checks.

Final validation after feature-gating: default cargo check --locked PASS; cargo check --locked --features native-vot PASS; cargo test --locked player::mpv:: PASS (13 passed, 0 failed); full cargo test --locked PASS (116 passed, 0 failed, 25 ignored); git diff --check PASS. No live Yandex call or media upload. No commit, push, PR or upstream write.


## 2026-11-26 — Pinned libmpv DLL and real engine lifecycle test

The Windows dependency was obtained from the exact source pinned by this repository's .github/workflows/windows.yml:
- Release: shinchiro/mpv-winbuild-cmake 20261111.
- Archive URL: https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261111/mpv-dev-x86_64-20261111-git-bcde6b93cc.7z
- Archive SHA-256 verified before extraction: 273c079b11ea5575822f972756f4c9a71149a5c10130353abeb8586738938452.
- Extracted DLL product version: v0.42.0-38-gbcde6b93c; size 121,789,952 bytes; SHA-256 88504ee5560942a955405e99dfb5971368e4cf851321f36565bf2a667271db1b.
- Installed locally at D:\Develop\Stream-Tube-Desktop\third_party\mpv\libmpv-2.dll. Git confirms the directory is ignored by .gitignore; the binary is not tracked.
- A previous libmpv bundled with IviTube was not reused; it had product version v0.41.0-1227-ge471496c5 and a different hash.
- Windows System32 already contains vulkan-1.dll. Windows LoadLibraryW loaded the pinned DLL successfully.

Manual ignored-by-default runtime test added in src/player/mpv.rs and separately executed:
- Mpv::new initialized the actual pinned libmpv with the application's libmpv render path (vo=libmpv).
- Test generated two local 20-second PCM WAV fixtures, loaded the original, observed its track-list ID, added the second local audio track, identified the new external track ID, activated the sidechain lavfi-complex graph, cleared the graph and removed only the translated track.
- Result: 1 passed, 0 failed. The test uses ao=null, so it validates the real engine/command/property/filter lifecycle but does not validate audible output through a speaker or audio/video synchronization.
- No remote URL, YouTube, Yandex endpoint, worker, or media upload was involved.

Regression after adding the test: default cargo check --locked PASS; opt-in cargo check --locked --features native-vot PASS; cargo test --locked player::mpv:: PASS (13 passed, 1 ignored by default); full cargo test --locked PASS (116 passed, 0 failed, 26 ignored); git diff --check PASS.

Next: test audible local playback through a real audio output device, then pause/seek/speed/buffering/reload/stop and audio/video drift. UI/consent, provider task ownership and live Yandex interoperability remain unimplemented. No commit, push, PR or upstream writes.

## 2026-11-27 03:12 MSK — Forced WASAPI muted playback smoke test

- Added ignored-by-default Windows manual test `pinned_libmpv_opens_wasapi_output_muted` in `src/player/mpv.rs`.
- The test forces `ao=wasapi`, sets `mute=yes` and `volume=0` before loading/starting a generated local PCM WAV, and never sends an audible signal intentionally.
- It waits for the actual libmpv `PlaybackRestart` event and a positive advancing `time-pos`; both conditions passed. Result: **1 passed, 0 failed, 0.35 s**.
- The existing `ao=null` track/mix/cleanup runtime test was rerun unchanged and also passed: **1 passed, 0 failed, 0.17 s**.
- Interpretation: the pinned libmpv runtime can start playback with the forced Windows WASAPI backend; this is stronger than the prior `ao=null` test. It does not prove audible output, endpoint volume/mixer routing, sound quality, long playback stability, or A/V synchronization.
- Both manual tests use only generated local WAV fixtures. No YouTube, remote URL, Yandex API, worker, network media transfer or upload occurred.
- Regression: default `cargo check --locked` PASS; `cargo check --locked --features native-vot` PASS; full `cargo test --locked` **116 passed, 0 failed, 27 ignored**; `git diff --check` PASS. The ignored count increased by one because the new manual WASAPI test is ignored by default.
- No commit, push, PR, upstream write, UI integration or production configuration change.
- Next: after explicit approval, test actual audible playback at a low controlled volume; then verify pause/seek/speed/reload/stop and A/V drift. Keep the existing muted WASAPI test as a safe regression test.


## 2026-11-27 — Low-volume WASAPI playback and lifecycle

- Added ignored-by-default manual Windows test `pinned_libmpv_wasapi_audible_playback_lifecycle` in `src/player/mpv.rs`.
- Forces `ao=wasapi`, `mute=no`, and mpv software volume `5` (5%); generates a local 20-second 440 Hz PCM WAV fixture. It does not change Windows master volume or any device settings.
- The real pinned libmpv test passed. It verified `PlaybackRestart`, advancing `time-pos`, pause command, exact seek to approximately 2.0 s, speed 1.25x, resume with advancing clock, stop, reload with `FileLoaded`, and a final stop.
- Interpretation: the audio samples were sent through the active WASAPI playback path with mpv volume capped at 5%. Software test evidence does not independently measure speaker output, Windows endpoint/master volume, acoustic level at the listener, sound quality, or long-duration stability.
- Re-ran the muted WASAPI test (mute=yes, volume=0) and the existing ao=null track/mix/cleanup test; both passed.
- All three manual native libmpv runtime tests passed in this session. Full regression: default cargo check PASS; opt-in native-vot cargo check PASS; full cargo test **116 passed, 0 failed, 28 ignored**; git diff --check PASS.
- No YouTube URL, remote media, Yandex API, worker, network upload, or user media was used. No commit, push, PR, upstream write, or production feature enablement.
- Remaining playback validation: buffering behavior under network stalls, cancellation during active playback, long-duration stability, real video/audio drift and synchronization. The manual lifecycle test uses an audio-only WAV fixture, not a video stream.


## 2026-11-27 — Synthetic A/V decode and synchronization telemetry

- Added `avsync` property observation behind `cfg(any(test, feature = "native-vot"))`; the default application build does not subscribe to this additional VOT/test property.
- Added ignored-by-default manual test `pinned_libmpv_decodes_av_and_reports_sync`. It creates a local 8-second synthetic MP4 using ffmpeg.exe (640x360, 30 fps test pattern + 48 kHz 440 Hz sine/AAC), loads it through the pinned libmpv `vo=libmpv` path and decodes both streams with `ao=null`.
- Observed: playback clock reached 1.033 s; video dimensions 640x360; 30 finite `avsync` samples; maximum absolute reported A/V offset **0.0333 s (33.3 ms)**. Test passed with a 150 ms upper bound.
- Scope: this validates synthetic-file demux/decode, video stream recognition and libmpv's A/V sync telemetry. It does not validate rendered frames on the actual desktop surface, WASAPI + video under load, real media variability, long-form drift, buffering stalls or subjective lip-sync.
- Re-ran all four ignored manual native libmpv tests in this session: synthetic A/V/avsync; low-volume WASAPI lifecycle (5% mpv volume); muted WASAPI (0 volume); and ao=null track/mix/cleanup. All passed.
- Full regression: `cargo check --locked` PASS; `cargo check --locked --features native-vot` PASS; `cargo test --locked` **116 passed, 0 failed, 29 ignored**; `git diff --check` PASS.
- No external media, YouTube URL, Yandex API, worker, network upload, or user media was used. No commit, push, PR, upstream write, UI integration or production feature enablement.
- Remaining: actual rendered video + WASAPI sync on the desktop path, buffering/network stalls, cancellation during active playback and long-duration stability.


### Follow-up correction — synthetic A/V test now runs on muted WASAPI

- The synthetic A/V test was upgraded from `ao=null` to forced `ao=wasapi` with `mute=yes` and `volume=0` before playback. No audible signal is intentionally emitted.
- Re-run passed: playback clock 1.033 s, 640x360 video, 30 `avsync` samples, maximum absolute offset 33.3 ms.
- This confirms the synthetic A/V demux/decode/sync telemetry while the Windows WASAPI backend is active and muted. Visual rendering to the desktop surface and audible A/V sync remain unverified.


## 2026-11-27 — Player UI, consent and direct-provider integration

### UI and data disclosure

The player menu now includes a feature-gated **AI voice-over (Yandex)** action. Selecting it opens a per-video confirmation that identifies the direct recipient `api.browser.yandex.ru`, displays the YouTube video URL, explains that yt-dlp may extract and upload original audio if requested by Yandex, and states that mpv will load the translated audio URL returned by Yandex. No source URL or audio is sent before confirmation. The confirmation is bound to the exact video ID.

### Runtime ownership and cancellation

- Provider work is dispatched through GPUI's blocking executor; the synchronous provider path is never run on the UI thread.
- Stop and video replacement cancel the active request and remove the translated track/mix.
- A shared active-track slot and per-player job mutex serialize mpv graph ownership. Stale callbacks only clean up if their translated track still owns the slot; a stale worker cannot clear a newer job's graph.
- The initial mix uses original gain 0.22, translated gain 1.0 and sidechain ducking.
- Target language follows the app UI language for now. Dedicated language/gain settings and persistent opt-in remain outstanding.

### Current protocol config checked against upstream

On 2026-11-27, the current public `FOSWLY/vot.js` source was inspected:
- `packages/shared/src/data/config.ts` pins component version `26.11.1.1124`, User-Agent, HMAC constant and package version `3.2.5`.
- `packages/shared/src/secure.ts` signs request bodies and session/path/version tokens with HMAC-SHA256.
- The Rust adapter's component version and User-Agent match the current config. The public HMAC constant is built in; `STREAMTUBE_VOT_CLIENT_KEY` remains an optional override.
- Reference: https://github.com/FOSWLY/vot.js/blob/main/packages/shared/src/data/config.ts

### Verification and boundaries

- `cargo check --locked --features native-vot`: PASS.
- `cargo test --locked --features native-vot -- --quiet`: 116 passed, 0 failed, 29 ignored.
- `cargo build --locked --features native-vot`: PASS.
- Locale parity: 10 valid JSON files, 844 keys each.
- `git diff --check`: PASS.
- No live Yandex request, video URL submission, audio upload, worker call or user-media transfer has been performed. Feature build is ready for local UI inspection; real voice-over remains dependent on live endpoint verification with explicit approval.


## Latest verified checkpoint — 2026-11-27 12:17 +03

- Fixed the origin builder: `Url::origin().ascii_serialization()` prevents duplicating the `https://` scheme. Regression test covers a standard HTTPS origin and a custom port.
- Live signed Yandex `POST /session/create` passed through the application's actual `AppHttpTransport`/`ureq` stack. The request sent only a random UUID and `video-translation` module identifier. Response secret was not logged or persisted.
- No video URL, source audio, translation creation, audio upload, worker call or user-media transfer was sent.
- Default and feature checks passed. Default and feature tests: **117 passed, 0 failed, 33 ignored**. Feature build PASS; `git diff --check` PASS.
- Current feature EXE: `target\debug\streamtube.exe`, 46,207,488 bytes; SHA-256 `4309B3E910AD79EB4AB69329C0A30502E5417FD5F5EB381E37E7B4E3D233F9B3`.
- Remaining live validation: translation request, `AUDIO_REQUESTED` flow, source audio upload, polling, final audio download, mpv external-track load/mix under live conditions. Require explicit approval for the exact video/data transfer before any media leaves the machine.


## Continuity checkpoint — 2026-11-27 12:46 +03

- Revalidated Git branch `feature/native-vot`, HEAD `60ba2443fa0afef9f5a33c4dae80f1ab97edf7e6`, origin fork and upstream original. Worktree remains uncommitted (17 tracked modifications, 9 untracked files); `git diff --check` exit 0.
- Current feature EXE hash: `4309B3E910AD79EB4AB69329C0A30502E5417FD5F5EB381E37E7B4E3D233F9B3` (46,207,488 bytes).
- Latest project validation recorded: default + feature checks PASS; default + feature test suites each 117 passed / 0 failed / 33 ignored; feature build PASS; four manual libmpv tests PASS; locale parity 10 × 844.
- Live signed session-create through AppHttpTransport passed with random UUID + module only. No source URL/audio, translation request, audio upload, worker or user media was transmitted.
- Important config correction: `STREAMTUBE_VOT_CLIENT_KEY` is optional override; the public HMAC default is built in. It is absent from Process/User/Machine environment scopes and is not required for session-create.
- Next: obtain explicit approval for a specific video/data transfer, then test the live translation/upload/poll/download path; separately finish persistent opt-in, language/gain/progress controls and real desktop A/V stability tests.


## 2026-11-27 13:38 +03 — Continuation verification and live-test isolation

- Current Mechrevo state: Windows 11 IoT Enterprise LTSC build 26100; CognitiveOS-Mechrevo commands succeed. UPA MCP calls timed out during this session; no service restart or duplicate tunnel was attempted.
- Git remains `feature/native-vot` at `60ba2443fa0afef9f5a33c4dae80f1ab97edf7e6`; 17 tracked files modified and 7 untracked paths; no Git mutation. `git diff --check` PASS.
- Default and `native-vot` Cargo checks PASS. Exact live signed session-create test PASS 1/1 through the application `AppHttpTransport`. Its source confirms it calls only `ensure_session()`; request contains a random UUID and module identifier. No video URL/audio is submitted.
- Offline mock end-to-end test `audio_requested_translation_uploads_then_poll_reaches_ready` PASS 1/1. This covers the state transition and mock audio PUT/poll sequence only; it is not live endpoint interoperability.
- Source inspection confirms the UI provider call is inside the per-video confirmation callback and the controller verifies the expected video ID. Cancellation and serialized mpv graph ownership are implemented. Existing manual mpv runtime tests were not repeated.
- **Live-test isolation:** translation creation transmits a real YouTube URL and request metadata. `AUDIO_REQUESTED` additionally causes yt-dlp to extract and upload original audio chunks to `api.browser.yandex.ru`. Do not run either operation until separate chat approval identifies one exact test video and explicitly permits the possible audio upload. The in-app consent dialog alone is insufficient.
- Planned sequence after approval: (1) one translation request; (2) record response status/translation ID in redacted form; (3) if `AUDIO_REQUESTED`, stream and upload bounded chunks in memory; (4) poll to terminal state; (5) record only returned audio URL hostname, not query tokens; (6) let mpv load/mix the returned track; (7) test stop/video-change cancellation and verify track/mix cleanup. Stop immediately on unexpected recipient, worker/proxy route, or unrecognized response.


## 2026-11-27 — Full regression after continuation review

- Default full test suite: **117 passed, 0 failed, 33 ignored**.
- `native-vot` full test suite: **117 passed, 0 failed, 33 ignored**.
- `cargo build --locked --features native-vot`: exit 0; target was already up to date. Existing EXE hash remains `4309B3E910AD79EB4AB69329C0A30502E5417FD5F5EB381E37E7B4E3D233F9B3` (46,207,488 bytes; last write 12:16:28 +03).
- `git diff --check`: PASS. No source changes in this continuation; only project documentation updated. Ignored manual/live tests were not run. No media transfer.


## 2026-11-27 14:31 +03 — Automatic Russian voice-over

### User-approved behavior

- Automatically process each playback-ready video whose detected original audio language is not Russian.
- Skip `ru` and `ru-*`; translate to `ru` regardless of app UI language.
- No per-video confirmation. User explicitly authorized automatic URL submission to `api.browser.yandex.ru` and conditional original-audio chunk upload when Yandex returns `AUDIO_REQUESTED`.
- Read original language from `StreamInfo`; when absent/unknown, query yt-dlp metadata. Do not infer from title or UI locale. If still unknown, skip rather than guess.
- Trigger once per video; cancellation and translated-track cleanup are bound to stop/video replacement. Match original mpv audio track language before falling back to selected audio.
- `native-vot` is now in Cargo default features; `--no-default-features` still compiles.

### Live evidence

- User-approved video: `https://youtu.be/L3YkPyaQCKc`, language metadata `en-US`, duration 314 s.
- Live Yandex translation completed: translation ID `500722718`, returned audio host `vtrans.s3-private.mds.yandex.net`, 30.23 s.
- Follow-up live integration test loaded the returned signed audio URL in pinned libmpv as external track ID 2 with a generated local WAV original track, activated the original+translation mix graph, then cleaned the graph and removed the external track: PASS.
- The temporary live-test harness was removed from source after execution. No signed URL/query token was recorded.

### Local validation

- Language gate unit test PASS.
- Default `cargo check --locked` PASS; full default suite 118 passed / 0 failed / 33 ignored.
- `cargo check --locked --no-default-features` PASS.
- Prior four manual pinned-libmpv tests remain valid; the live URL integration test adds a separate external-track/mix/cleanup proof.
- Default EXE built: `target\\debug\\streamtube.exe`, 46,243,328 bytes; SHA-256 `A7E4CCB5306369A82F0F45F70DA2D8123036956EA0AE59E86405B6F647447830` (2026-11-27 14:31:40).
- User confirmed automatic trigger and voice-over in the actual GPUI app. Remaining: verify Russian control video skip, video switching/cancellation and the new original-audio restoration behavior.


## 2026-11-27 15:06 +03 — Original audio selection restoration

- User confirmed the automatic VOT pipeline works in the actual app, then reported that disabling VOT did not restore original audio.
- Runtime diagnosis with the pinned Windows libmpv showed: `audio-add auto` preserves the original selected track when the translated external track is added; however, after activating/clearing `lavfi-complex` and removing the external track, mpv does not reliably reselect the original track.
- Production fix: save the original audio track ID when starting VOT; use `audio-add auto`; on cancellation/disable queue graph reset, external track removal, then `set aid <original_id>`. The failed mix-setup path also explicitly restores the original selection. The restore command is queued before a subsequent stop/reload. Worker cancellation checks shared track ownership before cleanup, preventing a late duplicate graph reset/removal after the UI path has restored the original track.
- Runtime test `pinned_libmpv_loads_tracks_builds_mix_and_cleans_up` now verifies: original remains selected after `audio-add auto`; after graph reset and external-track removal the original ID remains present but is not assumed selected; explicit `set aid` restores its selected flag. PASS on the pinned libmpv build with generated local WAV fixtures, no network/media transfer.
- Full default validation: `cargo check --locked` PASS; `cargo test --locked -- --quiet` — 118 passed / 0 failed / 33 ignored; `cargo build --locked` PASS; `git diff --check` PASS.
- Updated EXE: `target\debug\streamtube.exe`, 46,243,840 bytes, SHA-256 `6CCC8B6BF8491FB8BE434EDDEC6C4111BCF55C2D3A9FDDD5C6B9EAA639E3488A` (2026-11-27 15:06:31 +03).
- Await user verification of audible original audio after disabling VOT in the rebuilt app. No commit, push or PR.

## 2026-11-27 22:22 +03 — Upstream 0.7.7 and restart control

- feature/native-vot is now based on upstream main 6223dbcc4d9a3d1474b5a64e62b4deac1f06c5a3 (the v0.7.7-alpha release tag is 141a1d6; main includes subsequent PR #265 safer database repair). Fork origin/main was fast-forwarded to the same upstream commit.
- Feature implementation commit: 5d521ec; upstream merge commit: e223b1a. Upstream player changes were preserved alongside VOT; in particular, Player::play retains upstream remember_played and autoplay_next logic and adds VOT cancellation/reset.
- After VOT cancellation, a ready video with known non-Russian source language now exposes a clickable Restart voice-over action. It uses the existing controller start path, keeps per-video automatic deduplication semantics, and does not make the action available for Russian/unknown language cases.
- Added the restart string to all 10 locale JSONs. Upstream locale updates are preserved; all locales now have 891 keys.
- User confirmed the original audio returns after disabling VOT. Retry UI manual verification remains pending.
- Merged validation: cargo check --locked PASS; serial cargo test --locked -- --quiet --test-threads=1 — 153 passed / 0 failed / 38 ignored; cargo check --locked --no-default-features PASS; cargo build --locked PASS; pinned libmpv mix/cleanup/aid restoration test PASS; git diff --check PASS.
- One parallel full-suite invocation saw a transient ConnectionReset in the upstream loopback range-prefetch test; isolated test and serial full suite passed. This is recorded as a test flake, not a confirmed application regression.
- Current EXE: target\debug\streamtube.exe, 48,838,144 bytes, SHA-256 42BEB61F952F9598177B6178D7062CF371CB526FD05AB285A6E04BBFB54330A1 (2026-11-27 22:18:06 +03).


## 2026-11-28 — Audio mixer design / next base version

- Approved design: quick presets plus independent original/Russian gains, automatic original reduction, RMS Smart Ducking, fixed reduction, optional same-delta volume linking and translation boost (maximum final graph gain 4.0).
- Proposed implementation reuses the existing single libmpv `lavfi-complex` graph and external translated track; graph changes must not re-run Yandex or restart translation. Smart Ducking is a native FFmpeg sidechain approximation, not an exact reproduction of the userscript's gate/520 ms hold.
- Design and plan: `docs/superpowers/specs/2026-11-28-native-vot-audio-mixer-design.md`, `docs/superpowers/plans/2026-11-28-native-vot-audio-mixer.md`.
- Base-version note: the local merge in progress is v1.0.0 (`MERGE_HEAD=7da65e5`); fetched upstream main is now v1.0.1 (`3018208`), with player/view/controller/mpv refactors in `ab315cf`. Await choice to advance before implementation.

## 2026-11-28 — Upstream v1.0.1 sync and Russian fork README

- [CONFIRMED] Local `feature/native-vot` now includes upstream v1.0.1. Merge commits: v1.0.0 `e1f4e58788654be99f7df09d145feba5d4885c29`, v1.0.1 `99a3c6c6a7f55e54f16822b5a2011d9e0fc4ba99`. The latter has parents v1.0.0 merge and upstream main `30182085588a60f6d9251c42491d7c6990a782ac`; no rebase/force push.
- [CONFIRMED] Validation on merged v1.0.1 + Native VOT: `cargo check --locked` PASS; MPV focused tests 13 passed / 4 ignored; VOT focused tests 29 passed / 5 ignored; full serial suite 152 passed / 0 failed / 38 ignored; `cargo check --locked --no-default-features` PASS; `cargo build --locked` PASS; `git diff --check` PASS.
- [CONFIRMED] EXE: `target\\debug\\streamtube.exe`, 48,991,744 bytes, timestamp 2026-11-28 09:53:01 local; SHA-256 `2967ED34FC612D259F44A27F6F2A2411C4B9B65A4EE7F74412BD9F29160516C6`.
- [CONFIRMED] Fork default branch `main` fast-forwarded to upstream v1.0.1 `3018208`. Feature branch published with Native VOT and v1.0.1 base; after README synchronization its head is `88cd781210ab764eb2f04fa6884b78a8f2d98594`. No writes to the original upstream repository; no PR.
- [CONFIRMED] Public README updated in both fork branches in Russian. It explains the fork is independent/unofficial, summarizes Native VOT differences, states that the mixer is planned/not implemented, and discloses Yandex video URL/metadata and conditional source-audio processing. Default main README blob SHA `e41ff03f4187719d9454c0e42d4c0c298738ee55`; feature README blob SHA `9cfb86d43385933ebf18b3c16a67150314a16cf0`.
- [PENDING MANUAL GITHUB SETTING] Repository short Description field is still in English: `Native YouTube client for Windows in Rust, with SponsorBlock, DeArrow and Return YouTube Dislike built in`. GitHub connector exposes repository metadata read but no update-repository-description action. Suggested Russian Description: `Русскоязычный форк Stream Tube для Windows и Linux: нативный клиент YouTube на Rust/GPUI с SponsorBlock, DeArrow и Return YouTube Dislike. В экспериментальной ветке — автоматическая русская AI-озвучка (Yandex Native VOT); микшер озвучки в разработке.`
- [CONFIRMED] Five project continuity docs and `docs/superpowers/` mixer spec/plan remain uncommitted in the local working tree. Preserve them; do not use broad Git staging. No mixer implementation has started.
- [NEXT] Manually edit repository About → Description using the proposed Russian text. Then continue approved Native VOT mixer plan on top of v1.0.1; plan path `docs/superpowers/plans/2026-11-28-native-vot-audio-mixer.md`.

## 2026-11-30 — Mixer graph update scheduling

- The mixer UI now treats Slider Change as preview-only and applies the graph on Release. This reduces graph replacement to one request per completed adjustment.
- `apply_vot_mixer_settings()` serializes graph command enqueueing under `vot_graph_lock`, releases the lock, then awaits mpv acknowledgement. Do not move the acknowledgement wait back inside the lock or onto the GPUI thread.
- Cancellation and safe reload increment the mixer revision so pending requests cannot publish stale state. Safe reload invalidates the video on the UI thread without waiting for the graph lock.
- mpv's `lavfi-complex` graph replacement can request an exact refresh seek. FFmpeg `amix` uses input 0's PTS for output while other inputs are mixed from sample FIFOs. This is a plausible synchronization hazard, but the synthetic fixture has not reproduced the user's real-stream drift.
- Do not add `aresample=async`, alter `amix` EOF behavior, or claim A/V sync fixed without a controlled test. The pinned-libmpv synthetic A/V fixture reported max absolute A/V sync 33.3 ms but did not exercise graph replacement or Yandex.
- Candidate release build is available in `target/release/streamtube.exe`; it was not installed. The installed EXE hash differs and must be preserved until its provenance and the real playback result are reviewed.