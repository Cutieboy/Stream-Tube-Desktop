# Changelog

## 2027-01-01 — Milestone A follow-up: defer production `/video-translation/cache` preflight

- Removed the unconditional `check_translation_cache()` call from `translate_video_with_audio_with_sleeper` in `src/vot/provider.rs` after audit found its result was discarded (`let _ =`).
- Preserved the verified `/video-translation/cache` protobuf codec in `src/vot/proto.rs` and kept `check_translation_cache()`, `CACHE_PATH`, and `ServerCacheStatus` under `#[cfg(test)]` to retain OAuth-isolation and HTTP-error test coverage without production dead-code warnings.
- Production preflight invocation is deferred; no latency, upload, or time-to-first-audio improvement is claimed.

## 2027-01-01 — Milestone A: server-side `/video-translation/cache` preflight

- Added protobuf request/response types and decoders for Yandex `/video-translation/cache` in `src/vot/proto.rs` matching `FOSWLY/vot.js` `yandex.proto`.
- Added `CACHE_PATH`, `ServerCacheStatus`, and fail-soft `YandexVotClient::check_translation_cache()` in `src/vot/provider.rs` before `begin()`, keeping `default` and `cloning` independent and OAuth isolated to Live/Cloning requests.
- Added 4 unit tests across `src/vot/proto.rs` and `src/vot/provider.rs` and updated 3 existing mock test queues; `cargo test --locked --features native-vot vot::` passed (61 passed; 0 failed; 5 ignored).

## 2027-01-01 — Upstream v1.2.5 integration and Windows deployment

- Merged upstream stable release `v1.2.5` (`7659f82c0049508d3b0b163b58c862e2bb99acc2`) into `integration/upstream-1.0.7` (previous head `5f60862a29192bb4b64e541d65638c329dacb442`).
- Resolved conflicts in `README.md`, 15 locale JSON files (1067 keys each), `src/player/controller.rs`, `src/player/view.rs`, and `src/store.rs` while preserving Native VOT, Yandex OAuth/PKCE, DPAPI, Smart Mix, Live Voices, F-1 through F-5 fixes, and proxy regression tests.
- Verified `cargo check --locked --no-default-features`, `cargo test --locked --features native-vot -- --test-threads=1` (371 passed, 0 failed, 55 ignored), and `cargo build --release --locked --features native-vot`.
- Deployed `streamtube.exe` (46,016,512 bytes, SHA-256 `D0FE93DB3D0573A980312F448F7AB50519BA49C8736F93D2A50F9F6F14445ACC`) over `D:\Programs\Stream Tube` and confirmed launch.

## 2026-12-27 — Native VOT adaptive polling and in-memory cache

- Reduced default Yandex VOT polling interval from 30s to 10s with 1–15s adaptive clamping, HTTP `Retry-After` support (clamped to 1–60s), and bounded transient `429`/`503` retries (max 2 consecutive).
- Added 30-minute in-memory translation cache (`src/vot/cache.rs`, max 128 entries) keyed by video ID, normalized source/target language, and voice mode, with URL expiry/accessibility validation, Live→Standard standard-key storage, live-cache clearing on OAuth logout, mpv load-failure invalidation, and per-key singleflight deduplication.
- Documented Objective 3 audit (active YouTube audio stream reuse blockers and `yt-dlp` latency/size measurements on `L3YkPyaQCKc`) in `docs/vot/INTEGRATION_NOTES.md`; retained `YtDlpAudioStream`.

## 2026-12-25 — Upstream v1.2.0 integration

- Merged upstream release `v1.2.0` (`293562d6122cd546f651748ca5001fde9b291d4e`) into `integration/upstream-1.0.7` (previous head `0203676bd2a0acb75ca6cf468fd3eb90240900e5`).
- Resolved 4 conflicted files (`README.md`, `src/player/controller.rs`, `src/player/mpv.rs`, `src/player/view.rs`), preserving Native VOT, Smart Mix (`vot_mixer`), Yandex OAuth/PKCE/DPAPI, `default = ["native-vot"]`, and both proxy 502 regression tests.
- Locale parity: 15 JSON files in `src/i18n/locales/`, 1038 keys each.
- Verified `cargo check --locked --no-default-features`, `cargo test --locked --features native-vot -- --test-threads=1` (329 passed, 0 failed, 51 ignored), and `cargo build --locked --release --features native-vot`.

## 2026-12-14 — Upstream v1.0.7 integration, Yandex OAuth MVP, and GitHub migration

- Integrated upstream `v1.0.7` (`0d2435f680fdab078aab4e2c4e7e40e348a2b82d`) into `integration/upstream-1.0.7`, reconciling `src/store.rs`, `src/player/controller.rs`, `src/player/view.rs`, `README.md`, `.gitignore`, and 15 locale JSON files (1009 keys each).
- Restored and committed Yandex OAuth MVP (`src/vot/oauth.rs`, Settings UI, DPAPI storage, PKCE S256, `Authorization: OAuth <token>` isolation) from `stash@{0}`.
- Preserved Native VOT, Smart Mix, and `vot_reload_retry` lifecycle logic.
- Verified `cargo test --locked --features native-vot -- --test-threads=1` (300 passed, 0 failed, 50 ignored) and `cargo build --locked --release --features native-vot`.


## 2026-11-29 — Live Native VOT / pinned libmpv diagnostic

- For video `XSVMmPcnjBQ`, app `translate_video()` received Yandex `READY`; translated audio host was `vtrans.s3-private.mds.yandex.net`.
- System yt-dlp (`C:\Program Files\yt-dlp\yt-dlp.exe`) reported `language=en`; audio formats also reported `en`.
- A temporary ignored runtime test loaded the real Yandex HTTPS audio URL into pinned libmpv as external track ID 2, then received a successful `lavfi-complex` mix command reply against local synthetic original track ID 1 (1 passed).
- Temporary source test was restored; `git diff --check` passed and working tree is clean. No installed EXE/source change.
- This does not verify controller auto-trigger on a real playback event, YouTube track metadata/selection, or audible device output. User reports UI visible but no audible Russian voice-over; root cause remains unresolved.

## 2026-11-29 — Upstream 1.0.2 integration candidate and Native VOT mixer hardening

- Integrated upstream `main` at `59fad98695499f17f79081d7250c6b6a15431f63` into the fork candidate based on `2724297f0b362a5a0796dfea9d40a2a3d2136f72`; resolved overlapping player and locale changes while preserving fork-specific VOT code.
- Fixed linked Original/Translation slider thumb synchronization in both directions without dispatching a second slider event.
- Clear transient mixer preview on terminal VOT job failure; added regression coverage.
- Locale parity: 10 JSON files x 936 keys, identical key sets.
- Validation: serial suite 172 passed / 0 failed / 38 ignored; no-default-features check passed; pinned libmpv graph/track/cleanup runtime test passed. A parallel-only localhost range-prefetch test reset was isolated and passed on retry.
- Release build PASS: 43,497,984-byte EXE, SHA-256 `25E8C481AE1B979A349E316C2E8E27253FD44FA0CF0CC53B16A8FD0366BE1BD6`; isolated GUI startup smoke test PASS. Synthetic sidechain test PASS: -8.14 dB original attenuation during voice bursts and full recovery in silence. Installed EXE replaced after full backup; post-install isolated startup smoke test passed. Real listening and manual VOT/mixer validation remain with the user.

## 2026-11-26 — Workspace bootstrap and VOT feasibility research

- Cloned the public Cutieboy fork into the canonical workspace and checked out `feature/native-vot`.
- Configured the original Stream Tube repository as the `upstream` remote; no upstream writes were made.
- Verified local HEAD `60ba2443fa0afef9f5a33c4dae80f1ab97edf7e6`, origin/upstream remotes and working-tree state.
- Excluded local VOT research snapshots under `_work/` using local `.git/info/exclude`; this does not modify the upstream `.gitignore`.
- Cloned read-only VOT research snapshots: `voice-over-translation`, `vot.js`, and `vot-cli`.
- Confirmed that VOT has a reusable core client/provider, but some YouTube translations require downloading original audio and uploading it in chunks.
- Identified Yandex API/session endpoints and the worker/media-proxy configuration; exact auth/routing/region behavior remains under investigation.
- Confirmed privacy constraint: no real translation request or media upload performed.
- Baseline `cargo check --locked` passed on Windows (exit code 0, 224.95 s; 13 dead-code warnings).
- Confirmed Rust 1.98.0 / Cargo 1.98.0; `third_party\mpv` is absent, so runtime playback validation remains blocked.
- `git diff --check` passed for the tracked diff.
- No Stream Tube implementation changes, commit, push or PR.


## 2026-11-26 — VOT protocol and audio playback research

- Pinned local source revisions for the VOT extension, `vot.js`, and `vot-cli`.
- Documented protobuf session/translation/audio-upload messages and HMAC-SHA256 session-header flow; no user credentials or secrets were recorded.
- Confirmed that the VOT worker receives signed headers via `X-VOT-Headers`, including the per-session secret; worker is a separate trust boundary.
- Found multiple inconsistent worker hostnames across VOT core and extension documentation; endpoint must be configurable.
- Read-only HEAD probes show mixed current-route results; no translation API or media payload was sent.
- Identified a single-libmpv architecture using `audio-add` + `lavfi-complex`; track-list parsing and async command completion are missing in the current wrapper.
- FFmpeg synthetic-input mix/ducking graph test passed; libmpv runtime test is still blocked by missing `libmpv-2.dll`.
- No application source changes, commit, push or PR.


## 2026-11-26 — Provider-neutral state-machine prototype

- Added test-only `src/vot.rs` request/chunk/reply/job-state models and provider trait.
- Added mock provider tests for WAITING → AUDIO_REQUESTED → chunk upload → PARTIAL → READY, cancellation, mismatched IDs and invalid chunk sequences.
- `cargo test --locked vot::tests`: 5 passed, 0 failed.
- Formatted only the new file. Global `cargo fmt --check` reveals pre-existing formatting drift across unrelated files; no global formatting was applied.
- No production runtime, network or playback integration yet.


- Post-prototype `cargo check --locked` passed; targeted rustfmt check for `src/vot.rs` passed. Global rustfmt check remains blocked by existing repository-wide formatting drift.


## 2026-11-26 — Offline protobuf/HMAC codec

- Added `src/vot/proto.rs`, reachable only through the `#[cfg(test)]` VOT module.
- Implemented schema-based protobuf session request/response, translation request/response and audio upload request/response wire support.
- Added malformed/truncated payload checks, unknown-field skipping, exact nested audio-chunk wire fixture and HMAC-SHA256 RFC 4231 test vector.
- Reused existing `sha2` dependency; no dependency or lockfile changes.
- `cargo test --locked vot::`: 13 passed, 0 failed. `cargo check --locked`: PASS with 13 existing warnings. Targeted rustfmt and `git diff --check`: PASS.
- Codec/HMAC remain offline and test-only; no static key, credentials, network calls or media transfers. No production provider/playback/UI changes, commit, push or PR.



## 2026-11-26 — Native provider and streaming audio transfer (offline/mock-tested)

- Added opt-in Cargo feature `native-vot`; default features remain empty and `src/main.rs` only includes VOT for tests or the explicit feature.
- Added Yandex protobuf/HMAC provider: session create/cache, signed translation request, audio PUT, status mapping and active translation ID checks. Direct API transport uses the application's shared HTTP agent/proxy/IP preferences.
- Added direct API configuration through `STREAMTUBE_VOT_API_ORIGIN` (default API host) and `STREAMTUBE_VOT_CLIENT_KEY`; no key is embedded in source or fixtures. OAuth and worker/media-proxy paths are excluded. *(Note: Lively Voice was initially excluded here on 2026-11-26, but later integrated directly on 2026-11-29; see below).*
- Added bounded yt-dlp stdout-to-chunk transfer using the app's existing downloader path, proxy and IPv4 setting; stderr is drained independently and bounded; process-tree cancellation and 3-attempt serial chunk retries are implemented.
- Added blocking `translate_video_with_audio` orchestration for initial request, one `AUDIO_REQUESTED` upload, immediate re-request and bounded WAITING/PART_CONTENT polling. It is not called by app startup or UI and must only run on a blocking/background executor.
- Added final-chunk validation and callback from successful chunk upload into the provider-independent state machine.
- Validation: targeted rustfmt PASS; default `cargo check --locked` PASS; opt-in `cargo check --locked --features native-vot` PASS; `cargo test --locked vot::` PASS (26/26); `git diff --check` PASS.
- Tests use local mock transport only. No real Yandex session, video URL submission, audio upload or worker call. UI/consent, translated track playback, full repository test suite and live interoperability remain pending. No commit/push/PR.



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

## 2026-11-26 — libmpv track-list, async commands and translation mixing adapter

- Added copied \`track-list\` Node parser / owned \`MpvTrack\` snapshots and readiness tracking.
- Added unique high-bit \`reply_userdata\`, \`MPV_EVENT_COMMAND_REPLY\` dispatch, pending async waiter routing, overflow-safe ID allocation and shutdown failure propagation.
- Added HTTPS validation, translated \`audio-add\` plus track-ID discovery, \`audio-remove\`, \`lavfi-complex\` mix graph builder (normal mix / optional sidechain ducking) and blocking graph-reset/track-cleanup helper.
- Targeted mpv tests: 13 passed, 0 failed. Default + \`native-vot\` Cargo checks passed. Full suite: 116 passed, 0 failed, 25 ignored. \`git diff --check\` passed.
- Runtime playback remains unverified because matching \`libmpv-2.dll\` is missing. No UI/consent integration and no live Yandex/network media upload. No commit/push/PR.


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


## 2026-11-27 — Native VOT player UI integration

- Added a feature-gated player-menu entry for Yandex AI voice-over and a per-video confirmation with recipient and data-flow disclosure.
- Bound confirmation to the exact video ID; changed-video confirmation is rejected before provider invocation.
- Connected direct Yandex provider and libmpv external audio/mix adapter through GPUI's blocking executor.
- Added cancellation on video change/stop, shared translated-track ownership and serialized VOT jobs to avoid stale cleanup clearing a newer mix graph.
- Pinned the current public HMAC config from FOSWLY/vot.js 3.2.5; component version 26.11.1.1124 and User-Agent match upstream. Environment key is now an optional override, not a required secret.
- Updated all 10 locale JSON files with the same 844 message keys.
- Verification: feature cargo check PASS; feature test suite 116 passed, 0 failed, 29 ignored; feature build PASS; git diff --check PASS.
- No live Yandex request or source-audio upload. No commit/push/PR.


## 2026-11-27 — Native player UI, protocol pin and feature build

- Completed the feature-gated player-menu action and per-video consent flow for direct Yandex voice-over; provider work runs on GPUI's blocking executor and mpv mix ownership is serialized across cancellation/restart.
- Verified current `@vot.js/core` / `@vot.js/shared` 3.2.5 configuration from npm: the Rust adapter's component version, User-Agent and built-in public HMAC constant match; the environment variable remains an optional override.
- Default checks and tests passed: `cargo check --locked`; `cargo test --locked` — 116 passed, 0 failed, 33 ignored.
- Feature checks and tests passed: `cargo check --locked --features native-vot`; `cargo test --locked --features native-vot -- --quiet` — 116 passed, 0 failed, 33 ignored.
- Feature-enabled build passed. `target\debug\streamtube.exe`: 46,206,464 bytes; SHA-256 `483A3DFB17136AF950D7A48B214DF422879E2A35272329889D9ADFC74EEBEA6B`.
- New VOT modules and `src/api/http.rs` pass targeted rustfmt; `git diff --check` passes. Four manual pinned-libmpv runtime tests passed with generated local media fixtures.
- No live Yandex session/request, video URL submission, audio upload, worker call or user-media transfer has been performed. Live interoperability remains unverified.
- No commit, push, PR or upstream write.


## 2026-11-27 — Yandex origin normalization and live session handshake

- Fixed `YandexVotClient::new()` constructing a malformed origin (`https://https://host`) by using `Url::origin().ascii_serialization()`.
- Added a regression test covering standard HTTPS origin, endpoint URL construction and a non-default port.
- Verified the real signed `POST /session/create` through the application's `AppHttpTransport`/`ureq` path: PASS. The request contained only a random UUID and the `video-translation` module identifier; no video URL or audio was sent. The session response was consumed without logging or persisting its secret.
- Full default and feature suites: 117 passed, 0 failed, 33 ignored. Default and feature `cargo check --locked` PASS; feature build PASS; `git diff --check` PASS.
- Rebuilt feature EXE: `target\debug\streamtube.exe`, 46,207,488 bytes; SHA-256 `4309B3E910AD79EB4AB69329C0A30502E5417FD5F5EB381E37E7B4E3D233F9B3`.
- Translation creation, audio upload, polling and final audio retrieval remain untested against live Yandex. No video URL submission, source-audio upload, worker call, user-media transfer, commit, push or PR.


## 2026-11-27 — Native VOT safe regression checkpoint

- Re-ran the live signed Yandex session-create smoke test through `AppHttpTransport`: **1 passed**. It sends only a random UUID and `video-translation` module identifier; no YouTube URL or media.
- Re-ran the offline mock `AUDIO_REQUESTED → audio PUT → poll → FINISHED` test: **1 passed**. No external request or source audio transfer.
- Default and opt-in `native-vot` `cargo check --locked` both passed; `git diff --check` passed.
- Verified UI invocation remains behind the per-video confirmation callback and expected-video-ID check; cancellation/serialized mpv graph ownership remain in place.
- No source-code changes, real translation request, audio upload, commit, push or PR in this checkpoint. Live pipeline remains gated on explicit approval for one exact test video and possible source-audio upload.


## 2026-11-27 — Full local regression revalidated

- Default and `native-vot` full suites both passed: **117 passed, 0 failed, 33 ignored** each.
- `cargo build --locked --features native-vot` exited 0; Cargo found the feature EXE up to date (46,207,488 bytes; SHA-256 `4309B3E910AD79EB4AB69329C0A30502E5417FD5F5EB381E37E7B4E3D233F9B3`).
- `git diff --check` PASS. Ignored live/manual tests were not run; no video URL or media was sent.


## 2026-11-27 — Automatic Russian voice-over

- Per user request, changed Native VOT from per-video manual confirmation to automatic processing on playback-ready for every video whose detected original audio language is not Russian. Russian videos are skipped; target language is always `ru`.
- Removed per-video confirmation prompt. User explicitly authorized automatic YouTube URL submission to Yandex and conditional original-audio chunk upload on `AUDIO_REQUESTED`.
- Added conservative language gate and yt-dlp metadata fallback when StreamInfo does not expose original language; unknown language is not guessed.
- Added per-video deduplication, original audio-track language matching and wait for mpv track-list readiness. Existing stop/video-change cancellation and stale-job ownership remain.
- Made `native-vot` part of Cargo default features; `--no-default-features` remains available.
- Live Yandex translation for approved video `L3YkPyaQCKc` passed (translation ID `500722718`, audio host `vtrans.s3-private.mds.yandex.net`, 30.23 s). Follow-up live test loaded that URL in pinned libmpv, activated the mix graph, then removed the translated track and graph: PASS.
- Local validation: language gate PASS; default tests 118 passed / 0 failed / 33 ignored; default check and no-default-features check PASS; `git diff --check` PASS.
- Rebuilt default EXE after cancellation-race hardening (Native VOT included by default): `target\\debug\\streamtube.exe`, 46,243,328 bytes, SHA-256 `A7E4CCB5306369A82F0F45F70DA2D8123036956EA0AE59E86405B6F647447830` (14:31:40 local).


## 2026-11-27 — Restore original audio when disabling automatic VOT

- Fixed mpv audio selection lifecycle: translated external audio is added with `audio-add auto`; the controller retains the original audio track ID and explicitly restores it after clearing the mix/removing the translation on cancellation or disable. Failed mix setup also restores the original selection. Worker-side cancellation cleanup now respects shared track ownership to avoid a late duplicate cleanup after UI restoration.
- Extended the real pinned-libmpv runtime test to inspect the selected track before/after mix cleanup and explicit restoration. PASS.
- `cargo check --locked`, full tests (118 passed / 0 failed / 33 ignored), `cargo build --locked`, and `git diff --check` PASS.
- Rebuilt default EXE: 46,243,840 bytes; SHA-256 `6CCC8B6BF8491FB8BE434EDDEC6C4111BCF55C2D3A9FDDD5C6B9EAA639E3488A`.

## 2026-11-27 — Upstream 0.7.7 integration and VOT restart

- Synced the fork main to latest upstream main 6223dbcc (the v0.7.7-alpha release tag is 141a1d6; upstream main adds PR #265 database-repair safety). Updated fork main via fast-forward only.
- Merged upstream main into feature/native-vot at e223b1a, retaining Native VOT and the upstream history/watch-history/UI/mobile/build changes. No force push, upstream push, or PR.
- Added a Restart voice-over player-menu action after cancellation, available only for ready playback with known non-Russian source language. Added translations to all 10 locale files.
- User confirmed the prior original-audio restoration fix returns the original audio after VOT is disabled.
- Validation on merged 0.7.7-alpha: cargo check --locked; serial full suite 153 passed / 0 failed / 38 ignored; cargo check --locked --no-default-features; cargo build --locked; pinned-libmpv track/mix/original-audio cleanup test; locale parity 10 × 891; git diff --check all PASS. One parallel localhost range-prefetch test had a transient connection reset; isolated and serial reruns passed.
- Default EXE: 48,838,144 bytes; SHA-256 42BEB61F952F9598177B6178D7062CF371CB526FD05AB285A6E04BBFB54330A1.


## 2026-11-28 — Native VOT Audio Mixer design

- User approved presets + advanced mixer for the original audio and Russian voice-over: Smart Mix, Fixed Reduce, Balanced, Translation Only; independent volumes; Smart Ducking; fixed reduction; linked volume; optional Audio Booster up to 4×.
- Saved design and five-task implementation plan under `docs/superpowers/`. No mixer implementation changes yet.
- During planning, discovered upstream v1.0.1 (main `3018208`) after the locally staged v1.0.0 merge. Its player regression/UI fixes modify the same files planned for the mixer; recommend updating the local feature base before implementation. Awaiting user choice/plan approval.

## 2026-11-28 — Upstream v1.0.1 sync and Russian fork README

- [CONFIRMED] Local `feature/native-vot` now includes upstream v1.0.1. Merge commits: v1.0.0 `e1f4e58788654be99f7df09d145feba5d4885c29`, v1.0.1 `99a3c6c6a7f55e54f16822b5a2011d9e0fc4ba99`. The latter has parents v1.0.0 merge and upstream main `30182085588a60f6d9251c42491d7c6990a782ac`; no rebase/force push.
- [CONFIRMED] Validation on merged v1.0.1 + Native VOT: `cargo check --locked` PASS; MPV focused tests 13 passed / 4 ignored; VOT focused tests 29 passed / 5 ignored; full serial suite 152 passed / 0 failed / 38 ignored; `cargo check --locked --no-default-features` PASS; `cargo build --locked` PASS; `git diff --check` PASS.
- [CONFIRMED] EXE: `target\\debug\\streamtube.exe`, 48,991,744 bytes, timestamp 2026-11-28 09:53:01 local; SHA-256 `2967ED34FC612D259F44A27F6F2A2411C4B9B65A4EE7F74412BD9F29160516C6`.
- [CONFIRMED] Fork default branch `main` fast-forwarded to upstream v1.0.1 `3018208`. Feature branch published with Native VOT and v1.0.1 base; after README synchronization its head is `88cd781210ab764eb2f04fa6884b78a8f2d98594`. No writes to the original upstream repository; no PR.
- [CONFIRMED] Public README updated in both fork branches in Russian. It explains the fork is independent/unofficial, summarizes Native VOT differences, states that the mixer is planned/not implemented, and discloses Yandex video URL/metadata and conditional source-audio processing. Default main README blob SHA `e41ff03f4187719d9454c0e42d4c0c298738ee55`; feature README blob SHA `9cfb86d43385933ebf18b3c16a67150314a16cf0`.
- [PENDING MANUAL GITHUB SETTING] Repository short Description field is still in English: `Native YouTube client for Windows in Rust, with SponsorBlock, DeArrow and Return YouTube Dislike built in`. GitHub connector exposes repository metadata read but no update-repository-description action. Suggested Russian Description: `Русскоязычный форк Stream Tube для Windows и Linux: нативный клиент YouTube на Rust/GPUI с SponsorBlock, DeArrow и Return YouTube Dislike. В экспериментальной ветке — автоматическая русская AI-озвучка (Yandex Native VOT); микшер озвучки в разработке.`
- [CONFIRMED] Five project continuity docs and `docs/superpowers/` mixer spec/plan remain uncommitted in the local working tree. Preserve them; do not use broad Git staging. No mixer implementation has started.
- [NEXT] Manually edit repository About → Description using the proposed Russian text. Then continue approved Native VOT mixer plan on top of v1.0.1; plan path `docs/superpowers/plans/2026-11-28-native-vot-audio-mixer.md`.

## 2026-11-29 — Native VOT reload and mixer diagnostics

- Fixed the reload lifecycle path to wait for cancellation, VOT job completion, acknowledged graph/track cleanup and original audio selection before replacing the current stream. Applies to quality/audio/decoder reload paths which use `load_current()`.
- Mixer graph updates now wait for mpv acknowledgement asynchronously and reject stale completion handling by revision.
- Verified with pinned libmpv local fixtures; full user-stream Smart Mix audibility and Live Voices remain open.


## 2026-11-29 — Full validation

- Full serial suite passed: 172 passed, 0 failed, 38 ignored.
- Release build completed: `target/release/streamtube.exe` (43,509,248 bytes; SHA-256 `518B11AAD0319F385F5AE15ABC34BAF453D217C7759C743F4ABE515165E2B5A7`).
- Installed executable was not replaced. Repository-wide rustfmt check reports pre-existing formatting differences; no unrelated formatting changes applied.


## 2026-11-29 — Installed Native VOT release

- Installed release EXE (`518B11AAD0319F385F5AE15ABC34BAF453D217C7759C743F4ABE515165E2B5A7`) to `D:\Programs\Stream Tube\streamtube.exe` after explicit user approval.
- Backed up prior installed EXE with verified SHA-256 `25E8C481AE1B979A349E316C2E8E27253FD44FA0CF0CC53B16A8FD0366BE1BD6` under `D:\Programs\_Backups\Stream Tube_2026-11-29_pre-native-vot-install\`.
- Installed executable launch smoke test passed (process remained alive for 6 seconds). Actual playback/audio behavior still requires user-side verification.


## 2026-11-29 — Live Voices and Smart Mix fixes

- Added a persistent Standard/Live Voices switch to the Native VOT mixer menu. Live Voices now sets Yandex protobuf `use_lively_voice`; the response's `is_lively_voice` is propagated. Fallback to Standard is limited to the server's explicit ordinary-voice-available response.
- Added protocol/provider tests. Full suite: 174 passed / 0 failed / 38 ignored; focused VOT: 31 passed / 0 failed / 5 ignored. Both feature and no-default-features checks PASS; locale parity 10 × 939; git diff --check PASS.
- Smart Mix PCM diagnostic on local synthetic tracks confirmed non-silent output after active graph hot-swap (1,920,000 output bytes; 959,200 non-zero samples). This does not resolve real YouTube playback silence.
- Prevented obsolete asynchronous mixer revisions from applying after newer requests and added non-sensitive selected-track/mute diagnostics after graph acknowledgement.
- Release EXE rebuilt: 43,556,352 bytes; SHA-256 `C1570E3DC4AFED56EBAFBF3F6700D47ADD2A3B51A9C2A698833BDCC1FD60039E`. Not installed; existing installed EXE left unchanged. No commit/push/PR.

## 2026-11-29 — Safe playback/VOT diagnostics (second diagnostic build)

- User authorized standing permission for code changes, rebuilds and reinstallations.
- Added persistent safe diagnostic events to `%APPDATA%\StreamTube\diagnostics\playback-diagnostics.log` for language gate/fallback, VOT provider stages, external mpv track addition (sanitized failure category), graph activation, original track snapshot, audio-only/quality toggles, `vid` mode, loadfile result, FileLoaded and PlaybackRestart track snapshots.
- No signed URLs, tokens, cookies, audio payloads or media URLs are logged.
- First diagnostic log showed Yandex READY twice; one external track add failed, a later add succeeded and the mix graph reached active state. Later attempts failed to identify the original audio track. Actual audibility remains unverified.
- Validation: `cargo check --locked --features native-vot` PASS; serial tests **174 passed / 0 failed / 38 ignored**; `cargo check --locked --no-default-features` PASS; release build PASS; `git diff --check` PASS.
- Installed diagnostic EXE SHA-256 `14CC683FFBAB10B52536641978698F9C39F579AD585596EC704813AA96F360F8`, 43,630,592 bytes. Backup of prior binary: `D:\Programs\_Backups\Stream-Tube_2026-11-29_diag2-preinstall_2026-11-29_21-27-01\streamtube.exe`.
- Next: real user test on `XSVMmPcnjBQ`, including Audio only ON/OFF once; inspect appended persistent log before changing playback code.


### Fixed — 2026-11-29
- Voice-style changes now restart the active native VOT translation instead of silently changing only the next request preference.
- Preserve and log Yandex's actual Live Voices/Standard Voices result separately from the requested mode.

## 2026-11-30 — Markdown formatting cleanup

- Fixed malformed heading boundaries where Markdown headings were concatenated directly to preceding list items or text in `TASKS.md`, `CURRENT_STATUS.md`, and `CHANGELOG.md`.
- Verified repository-wide Markdown structure with an automated scan; confirmed zero remaining concatenated heading defects.

## 2026-11-30 — Mixer update scheduling / GPUI responsiveness

- Slider `Change` now updates preview only; the mpv graph is applied on `Release`.
- `apply_vot_mixer_settings()` holds `vot_graph_lock` only while validating and enqueueing the graph command, then waits for mpv acknowledgement after releasing the lock.
- Cancellation and safe reload increment the mixer revision to invalidate stale requests; safe reload no longer acquires the graph lock on the GPUI thread.
- No production `amix` EOF behavior or `aresample` timestamp compensation was changed. Real playback A/V-sync root cause remains unconfirmed.
- Validation: full serial suite 174/0/38 ignored; focused controller tests PASS; pinned libmpv synthetic A/V and mix/cleanup fixtures PASS; `cargo check --locked`, release build and `git diff --check` PASS.
- Candidate release artifact: 43,576,320 bytes; SHA-256 `B89EFD8E38CDE10B3BE90AC82C884C6EB15303A80A2EB5016966E781F4ECE639`; not installed.

## 2026-12-01 — VOT failed-response translation_id handling fix

- Fixed `YandexVotClient::request_translation` / `reply_from_translation` in `src/vot/provider.rs` so `status == 0` (failed) responses with an empty `translation_id` no longer bail early with `VOT translation response omitted its translation ID`.
- Preserves Yandex's actual error message and allows `should_fallback_to_standard` to evaluate ordinary-voice fallback messages when `translation_id` is omitted.
- Added regression test `failed_response_without_translation_id_preserves_message`.
- Verified with `cargo test --locked --features native-vot -- --test-threads=1` (175 passed, 0 failed, 38 ignored) and `cargo build --locked --release --features native-vot` (SHA-256 `5419BB9A638137FED56D62CC9DE0022590F3C8E130F9260F35428B6CDFCBB314`).

## 2026-12-01 — Upstream v1.0.3 integration

- Merged official upstream tag `v1.0.3` (`b8d90756bdae746beab42f2589f218772f0f13b7`, `Merge pull request #376 from Avaneesh-Inamdar/fixes-1.0.3`) into `integration/upstream-1.0.2` (merge commit `16863e4`).
- Backup branch created before merge: `backup/pre-1.0.3-2026-12-01` at `a73f434`.
- Resolved conflicts in `README.md` (kept Russian fork README) and `src/player/controller.rs` (integrated `video_visible()`, `window_hidden`, `history_enabled`, and `0.08` ambient threshold while preserving all Native VOT, Live Voices, Smart Mix, `vot_reload_retry`, and `playback_diag!` code).
- Full serial test suite PASS: **185 passed, 0 failed, 39 ignored**.

## 2026-12-02 — Yandex OAuth MVP (PKCE + DPAPI)

- Added `src/vot/oauth.rs` implementing Yandex OAuth 2.0 Authorization Code + PKCE (`S256`), `verification_code` / callback URL parsing with `state` validation, token exchange, and Windows DPAPI encrypted token storage (`vot_oauth.dpapi`).
- Updated `src/vot/provider.rs` to load the DPAPI token in `YandexVotClient::from_environment()` and inject `Authorization: OAuth <token>` only into Live Voices `/video-translation/translate` requests (never `/session/create`, `/video-translation/audio`, or Standard Voices).
- Added offline tests for PKCE, callback parsing, state validation, token exchange errors, DPAPI roundtrip, and header isolation (`vot::` 37 passed, 0 failed, 5 ignored; release build PASS).

## 2026-12-02 — Yandex OAuth Settings UI & `status=7` Lifecycle

- Added Yandex Live Voices OAuth section to `src/ui/pages/settings.rs` (`Section::Player`): system-browser PKCE sign-in, verification code / callback URL input, background token exchange, and immediate sign-out.
- Updated `src/vot/provider.rs` (`reply_from_translation_with_auth`) so `status == 7` (`SESSION_REQUIRED`) clears stored DPAPI credentials when a token was present and reports actionable re-authentication/sign-in errors without triggering Standard Voices fallback.
- Added `status_7_distinguishes_missing_token_from_expired_token_and_never_falls_back` test; `vot::` tests and release build PASS.
