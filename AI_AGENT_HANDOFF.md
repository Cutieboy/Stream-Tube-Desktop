# AI Agent Handoff — Stream Tube / Native VOT

## Permanent Workflow Rule

> **After every source-code change, check the latest stable upstream release first, integrate it when newer, rebuild our fork with Native VOT, and deploy the fresh build over `D:\Programs\Stream Tube`.**

## Milestone A — Server-Side `/video-translation/cache` Codec (Preflight Deferred) — 2027-01-01

- **Branch / PR:** `integration/upstream-1.0.7` (PR #1, open in Draft). Upstream `v1.2.5` verified still latest stable.
- **Scope:** Milestone A groundwork only (no Milestones B or C, no `on_partial`, no partial MP3 playback, no `src/player/controller.rs` changes).
- **Changes:** Verified `/video-translation/cache` protobuf codec (`CacheRequest`, `CacheItem`, `CacheResponse`, `decode_cache_item`, `decode_cache_response`) is implemented in `src/vot/proto.rs` matching `FOSWLY/vot.js` `yandex.proto`. Following post-implementation audit, the unconditional `check_translation_cache()` call was removed from `translate_video_with_audio_with_sleeper` in `src/vot/provider.rs` because its result was discarded (`let _ =`). The helper and `CACHE_PATH`/`ServerCacheStatus` are retained under `#[cfg(test)]` to preserve OAuth-isolation and HTTP-error coverage without production dead-code warnings or an extra round-trip.
- **Note:** Production preflight invocation is deferred because the cache endpoint returns no audio URL or translation ID and its result is not yet consumed. Do not claim reduced latency, fewer uploads, or improved time-to-first-audio. Real-account OAuth / Live Voices E2E remains unverified.

## Upstream v1.2.5 Integration & Deployment — 2027-01-01

- **Branch / PR:** `integration/upstream-1.0.7` (PR #1, open in Draft).
- **Upstream base:** `Avaneesh-Inamdar/Stream-Tube-Desktop` `v1.2.5` (`7659f82c0049508d3b0b163b58c862e2bb99acc2`), merged on top of `5f60862a29192bb4b64e541d65638c329dacb442`.
- **Preserved:** Native VOT, Yandex OAuth/PKCE, DPAPI, Smart Mix, Live Voices, F-1 through F-5 fixes (atomic `CacheState -> InFlight::state` live invalidation + bounded 6s probe cancellation), and all proxy regression tests.
- **Verification:** `cargo check --locked --no-default-features` PASS, `cargo test --locked --features native-vot -- --test-threads=1` (**371 passed, 0 failed, 55 ignored**), `cargo build --release --locked --features native-vot` PASS.
- **Deployment:** `D:\Programs\Stream Tube\streamtube.exe` (46,016,512 bytes, SHA-256 `D0FE93DB3D0573A980312F448F7AB50519BA49C8736F93D2A50F9F6F14445ACC`), launched and confirmed running (PID 46896). Preserved `libmpv-2.dll`, `vulkan/`, `streamtube.portable`, `unins000.*`, and all user data.

## Native VOT Optimization State — 2026-12-27

- **Branch / PR:** `integration/upstream-1.0.7` (PR #1, kept open in Draft state), built on baseline `04d156ad9244705f9b8e88ead19e34b5fc2b4f56`.
- **Changes:** Adaptive polling (`src/vot/provider.rs`, `src/api/http.rs`), 30-min in-memory cache + singleflight deduplication (`src/vot/cache.rs`, `src/vot.rs`, `src/vot/oauth.rs`, `src/player/controller.rs`), and Objective 3 audit documented in `docs/vot/INTEGRATION_NOTES.md`.
- **Next recommended task:** Real-account Yandex OAuth / Live Voices E2E verification (`L3YkPyaQCKc`), then consider a separate update for post-`v1.2.0` `upstream/main` commits.

## Canonical GitHub State — 2026-12-25

- **Canonical repository:** `https://github.com/Cutieboy/Stream-Tube-Desktop`
- **Active branch:** `integration/upstream-1.0.7` (PR #1, kept open in Draft state).
- **Upstream base:** `v1.2.0` (`293562d6122cd546f651748ca5001fde9b291d4e`), merged on top of `0203676bd2a0acb75ca6cf468fd3eb90240900e5`.
- **Verified baseline:** `cargo check --locked --no-default-features` PASS, `cargo test --locked --features native-vot -- --test-threads=1` (329 passed, 0 failed, 51 ignored), `cargo build --locked --release --features native-vot` PASS.
- **Next recommended task:** Real-account Yandex OAuth / Live Voices E2E verification using authorized video ID `L3YkPyaQCKc`, followed by a separate update for post-`v1.2.0` `upstream/main` commits (53 commits ahead of `v1.2.0`).

## Canonical GitHub State — 2026-12-14

- **Canonical repository:** `https://github.com/Cutieboy/Stream-Tube-Desktop`
- **Active branch:** `integration/upstream-1.0.7` (based on `1d0667b` + Yandex OAuth MVP `88ea918` + upstream `v1.0.7` `0d2435f680fdab078aab4e2c4e7e40e348a2b82d`).
- **For future agents:** Continue development directly from `origin/integration/upstream-1.0.7` on GitHub. Do not rely on local `target/` caches (cleaned to save disk space).
- **Verified baseline:** `cargo test --locked --features native-vot -- --test-threads=1` (300 passed, 0 failed, 50 ignored) and `cargo build --locked --release --features native-vot` both pass.


## Диагностика отсутствующей русской озвучки — 2026-11-29

**Подтверждённые результаты для видео `XSVMmPcnjBQ` (404 с):**
- `yt-dlp` из системного пути `C:\Program Files\yt-dlp\yt-dlp.exe` возвращает `language=en`; аудиоформаты также помечены `en`. `settings.json` не задаёт отдельный `ytdlp_path`, но fallback через PATH разрешает бинарник.
- Реальный вызов приложения `crate::vot::translate_video()` для URL `https://www.youtube.com/watch?v=XSVMmPcnjBQ` получает от Yandex состояние `READY`; аудио размещено на хосте `vtrans.s3-private.mds.yandex.net`.
- Отдельный временный ignored runtime test на pinned `libmpv-2.dll` получил URL через `translate_video()`, успешно выполнил `audio-add`, обнаружил внешнюю дорожку `id=2` (исходная тестовая дорожка `id=1`) и получил успешный command-reply на `lavfi-complex` граф. Результат: `LIVE_VOT_MPV_RESULT=TRACK_LOADED_AND_MIX_ACKNOWLEDGED`; 1 passed.
- Временный тест в `src/player/mpv.rs` удалён в `finally`; исходный файл восстановлен побайтно. `git diff --check` PASS; рабочее дерево чистое.

**Что ещё НЕ подтверждено:**
- Runtime-путь `maybe_start_automatic_vot()` не наблюдался на запущенном пользовательском плеере; не доказано, что событие `PlaybackReady` приходит и запускает запрос для этого видео.
- Runtime mpv test использовал синтетический локальный WAV как original track, а не реальную YouTube-дорожку. Не проверены фактические `track-list` / language tags YouTube, выбор `original_audio_id`, вывод звука на устройство и слышимость перевода.
- Тест command-reply подтверждает принятие графа, но не акустический результат. Нельзя считать проблему исправленной.

**Текущая гипотеза для дальнейшей изоляции:** оставшийся дефект находится в соединении контроллера с реальными playback events / YouTube track metadata либо в фактическом аудиовыводе, а не в доступности Yandex API или базовой поддержке внешней HTTPS-дорожки и микшера libmpv. Это гипотеза, не установленная причина.

**Следующие шаги:**
1. Получить наблюдение из пользовательского запуска: состояние строки VOT (Detecting / Sending / Voice-over active / отсутствие строки), toast/ошибка и фактическое состояние плеера для `XSVMmPcnjBQ`.
2. Если VOT запускается, снять безопасную диагностику реального `mpv.tracks()` до/после добавления дорожки: ID, type, language, selected, external; URL и query не логировать.
3. Сопоставить `original_audio_id`, translation track ID и значения `vot_mixer` с фактическим `lavfi-complex`; проверить аудиовывод на WASAPI. Не менять настройки и не устанавливать новый EXE без отдельного согласования.
4. Только после локализации причины вносить fix, тестировать, собирать и отдельно согласовывать установку.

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


Updated: 2026-11-27

## Current authoritative checkpoint — 2026-11-27 22:22 +03

- Canonical workspace: `D:\Develop\Stream-Tube-Desktop`; branch `feature/native-vot`; latest upstream merge commit `e223b1a2ed3dec63b5cc420a0d81f96ac3763b58`. Branch contains VOT implementation commit `5d521ec236d606d8f02f7ae901cbd6867570b2a3` and a non-rewriting merge of `upstream/main` (`6223dbcc4d9a3d1474b5a64e62b4deac1f06c5a3`). Fork `main` was fast-forwarded to `6223dbcc`. The feature branch is being published to `origin`; do not push to upstream or create a PR unless separately requested.
- User's explicit product requirement: automatic Russian voice-over for every playback-ready video whose detected original audio language is not Russian. No per-video confirmation. Send the video URL to Yandex automatically; if `AUDIO_REQUESTED` is returned, automatically extract and upload source-audio chunks. Russian videos are skipped.
- `native-vot` is now included in Cargo default features (`default = ["native-vot"]`). `--no-default-features` remains available for a minimal build.
- Controller detects original language from StreamInfo; if unknown, it performs a yt-dlp metadata fallback. It never infers language from title or UI locale. Target language is fixed to `ru`, independent of app UI language. Original audio track is selected by matching its language before falling back to selected audio. Auto attempt is deduplicated per video; stop/video change cancels and cleans the old mix.
- Live test of user-approved `https://youtu.be/L3YkPyaQCKc` completed through the real Yandex pipeline: translation ID `500722718`; returned audio host `vtrans.s3-private.mds.yandex.net`; elapsed 30.23 s. The orchestration automatically handles `AUDIO_REQUESTED`; the test did not separately log whether that branch was returned. No worker/media-proxy route was used.
- Provider work runs on GPUI's blocking executor. Stop/video changes cancel work; serialized jobs and shared track ownership protect a replacement mix from stale cleanup.
- Current public `FOSWLY/vot.js` config remains pinned: component version `26.11.1.1124`; built-in public HMAC config; `STREAMTUBE_VOT_CLIENT_KEY` is optional. API origin `https://api.browser.yandex.ru`; `STREAMTUBE_VOT_API_ORIGIN` is optional.
- Verification after automatic-mode changes: default `cargo check --locked` PASS; language-gate unit test PASS; default full tests **118 passed, 0 failed, 33 ignored**; `cargo check --locked --no-default-features` PASS; `git diff --check` PASS.
- Current base is Stream Tube `0.7.7-alpha`. Latest upstream `main` is `6223dbcc` (newer than release tag `141a1d6`): it includes the v0.7.7 Google watch-history sign-in fix plus PR #265 safer startup database repair. Fork `origin/main` now points to this upstream head.
- Rebuilt default EXE: `target\\debug\\streamtube.exe`, 48,838,144 bytes, SHA-256 `42BEB61F952F9598177B6178D7062CF371CB526FD05AB285A6E04BBFB54330A1` (2026-11-27 22:18:06 +03).
- User confirmed the original audio returns after disabling VOT in the previous EXE. The second issue (no way to reselect translation on the same video) was caused by per-video auto-attempt deduplication plus an inert idle menu row. A **Restart voice-over** menu action now calls the existing translation startup path and is only enabled when playback is ready and the detected source language is known non-Russian. Manual UI verification of this new action is pending.
- Pinned-libmpv runtime test `pinned_libmpv_loads_tracks_builds_mix_and_cleans_up`: PASS on the merged 0.7.7 source; it verifies `audio-add auto`, mix activation, removal and explicit original `aid` restoration. mpv does not reliably restore the original selection by itself. Worker cancellation checks track ownership to prevent late duplicate cleanup.
- Post-merge validation: `cargo check --locked` PASS; `cargo test --locked -- --quiet --test-threads=1` **153 passed / 0 failed / 38 ignored**; `cargo check --locked --no-default-features` PASS; `cargo build --locked` PASS; `git diff --check` PASS; 10 locale files contain 891 keys each and include the restart action. A parallel full-suite run had one transient localhost `ConnectionReset` in the upstream range-prefetch test; the isolated test and serial full suite both passed.
- `CURRENT_STATUS.md` is the current factual source of truth. Older consent-gated/opt-in descriptions below are historical and superseded by this user instruction.

## Canonical workspace and Git boundaries

- Workspace: `D:\Develop\Stream-Tube-Desktop`
- Fork: https://github.com/Cutieboy/Stream-Tube-Desktop
- Working branch: `feature/native-vot`
- Origin: `https://github.com/Cutieboy/Stream-Tube-Desktop.git`
- Upstream: `https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop.git`
- Upstream issue: https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop/issues/64
- Do not commit to upstream, push, or create a PR without explicit user authorization. All development belongs on the fork branch.

Local Git metadata confirms HEAD points to `refs/heads/feature/native-vot`, origin points to the Cutieboy fork, and upstream points to the original repository. The branch tip was confirmed through GitHub as `60ba2443fa0afef9f5a33c4dae80f1ab97edf7e6` before the local clone.

## Current scope

Implement the user's requested automatic Russian voice-over in Stream Tube. Do not embed the browser extension/userscript. The user explicitly authorized automatic transfer of non-Russian video URLs to Yandex and conditional source-audio upload when `AUDIO_REQUESTED` is returned. No per-video prompt is wanted. Do not add worker/media-proxy routing or hidden recipients.

## Project architecture already inspected

- Rust 2024 + GPUI desktop application.
- libmpv is loaded through the dynamic wrapper in `src/player/mpv.rs`.
- Playback state, stream selection, audio tracks and volume are mainly in `src/player/controller.rs`.
- Player UI and audio-track controls are in `src/player/view.rs`.
- Settings UI is in `src/ui/pages/settings.rs`.
- Persistent settings normalization/storage is in `src/store.rs`.
- Current player uses one libmpv playback graph. No existing second audio source/mixer abstraction was identified in the inspected files.
- Existing caption pipeline should be reused where possible.

## VOT source research snapshots

Local read-only research snapshots are under:

`_work\2026-11-26\voice-over-translation`
`_work\2026-11-26\vot.js`
`_work\2026-11-26\vot-cli`

Important findings from the checked VOT main-branch source:

1. `@vot.js/core` exposes a reusable `VOTClient` with provider injection. Its default provider is `YandexProvider`.
2. The default Yandex API host in VOT shared config is `api.browser.yandex.ru`. The source also defines a worker host (`vot-worker.toil.cc`) and media proxy host (`media-proxy.toil.cc`). Do not hard-code these endpoints into Stream Tube.
3. Yandex provider creates a signed session via `/session/create`, then submits a protobuf translation request to `/video-translation/translate`.
4. For some new YouTube videos the API returns `AUDIO_REQUESTED`. The client must obtain original audio and upload it in chunks with PUT requests to `/video-translation/audio`. VOT's current shared config sets `minChunkSize` to 5,295,308 bytes.
5. VOT CLI uses yt-dlp to stream original audio, chunks it, uploads chunks through `provider.requestVtransAudio`, polls translation status, then downloads the translated audio URL.
6. The browser extension's audio acquisition uses browser-specific strategies (SABR, WEB_ABR and WEB_MSE_PROXY). These cannot be assumed reusable in the desktop app.
7. The extension code imports telemetry modules. Do not reuse the extension application layer or its telemetry. Evaluate the standalone core provider only, and ensure no hidden telemetry or extra data destinations are introduced.
8. VOT's own source is MIT-licensed; Stream Tube is also MIT-licensed.

At minimum, a remote translation flow can send the source video URL and original audio chunks to the selected service. The exact request payload, auth model, worker behavior, proxy routing and regional availability still require further verification.

## Historical privacy and per-video consent research (superseded by explicit automatic-mode authorization)

Stream Tube's `CONTRIBUTING.md` rejects new telemetry/analytics and unapproved data destinations. Before any real translation request:
- define exactly what is sent (video URL, audio bytes, language pair, and any metadata/auth);
- identify the recipient endpoint/provider;
- explain whether a worker or media proxy receives the data;
- make the feature disabled by default;
- require explicit user opt-in and provide a clear way to disable it.

No live translation request or media/audio upload has been made in this investigation.

## Toolchain / build environment

- Rust: `1.98.0`
- Cargo: `1.98.0`
- Stream Tube requires Rust 1.85+, so the installed toolchain meets the stated minimum.
- The repository README says Windows builds need `libmpv-2.dll` in `third_party\mpv\`. That directory is absent in the current clone; runtime playback validation is therefore blocked until the matching DLL is supplied.
- Baseline `cargo check --locked` **passed** (exit code 0, 224.95 seconds). It emitted 13 dead-code warnings and no compile errors. This was before any application source changes.

## Required next steps

1. Inspect VOT provider types, protobuf request encoding, worker provider and CLI authentication/configuration in detail. Never copy embedded secrets/HMAC constants into project docs.
2. Inspect Stream Tube's existing yt-dlp/download pipeline and libmpv capabilities. Decide whether translated audio can be played through a second libmpv instance or a supported external-audio path without breaking sync.
3. Build a provider-independent prototype and tests before modifying the GPUI UI.
4. Add explicit consent/settings persistence only after the data flow and endpoints are documented.
5. Add cancellation, timeout, retries, buffering limits, seek/restart semantics and language handling.
6. Build and test on Windows; actual playback testing requires libmpv DLL and explicit consent to send a public test URL/audio to the chosen service.
7. Update this handoff, `CURRENT_STATUS.md`, `CHANGELOG.md`, `TASKS.md`, and `docs/vot/INTEGRATION_NOTES.md` after material changes.

## Guardrails

- Never expose tokens, passwords, API keys or embedded HMAC values.
- Never send media or source URLs to Yandex/worker/proxy without explicit consent.
- No upstream commits or PRs without approval.
- No new dependencies until an isolated prototype proves they are necessary.
- Do not claim VOT works until build, provider request and synchronized playback tests pass.


## Research addendum — 2026-11-26 (protocol + playback)

Detailed source-level findings are in `docs/vot/PROTOCOL_AND_PLAYBACK_RESEARCH_2026-11-26.md`.

Pinned VOT snapshots:
- extension: `b2210b7cad3f536447b3bea8ea6cc0cd9aa0ac5b`
- vot.js: `990c9c1f632558a471f534cba3a633ee54ff9647`
- vot-cli: `4844193e812d1fb04927d95b9069c2ede2eb5f6b`

Confirmed:
- Session create returns a per-session secret and expiry; translation requests are protobuf + HMAC-SHA256 signatures.
- The default voice path does not require the optional OAuth token used by the Lively Voice option.
- `AUDIO_REQUESTED` requires original audio upload in chunks (current minimum 5,295,308 bytes).
- `VOTNextWorkerProvider` sends raw protobuf bodies and Base64 JSON of signed headers in `X-VOT-Headers`; the worker can see the session secret, source URL and uploaded audio. Worker implementation/retention is not verified.
- Hostnames differ between the current core config, extension README and changelog. Do not hard-code one without a provider setting.
- Existing Stream Tube yt-dlp download helper already has proxy, IPv4, progress, cancellation and retry handling, but writes files; VOT needs a bounded stdout-to-chunk helper.
- mpv supports `audio-add`, `audio-remove`, external tracks and runtime `lavfi-complex` mixing. The candidate architecture is one libmpv instance with a dynamically discovered track-list and an `amix`/sidechain graph.
- FFmpeg-only offline filter graph test passed. This is not yet a libmpv playback test.

Network HEAD probes only (no media/API payload):
- Yandex API and media-proxy root returned 404 over successful TLS.
- `vot-worker.toil.cc` and `vot.toil.cc` failed TLS handshake on the current PC route.
- Older Cloudflare worker returned 204; the extension README warns that hostname does not work in Russia.
- DNS returned synthetic-looking 198.18.x.x/fc00:: addresses; current probe does not prove direct ISP reachability in Russia.

No translation request, source video URL submission or audio upload was made. No application source code was changed. No commit/push/PR.


## Offline state-machine prototype — 2026-11-26

Added `src\vot.rs` and a `#[cfg(test)] mod vot;` declaration in `src\main.rs`. The module is test-only and does not affect production runtime.

The module contains provider-neutral request/chunk/reply/job-state types, a synchronous provider trait (must be called from a background executor), transition validation, translation-ID consistency, sequential chunk checks, and cancellation terminality. A mock provider drives the tests.

Validation: `cargo test --locked vot::tests` passed 5/5. `rustfmt --check src/vot.rs` passed after formatting only the new file. Global `cargo fmt --check` reports extensive pre-existing formatting differences throughout the repository; do not run global `cargo fmt` because it would reformat unrelated files. No live network or media transfer.


## Offline protocol codec milestone — 2026-11-26

Added test-only `src\\vot\\proto.rs` and included it from `src\\vot.rs`. It implements protobuf encoding/decoding for session create, video translation request/response and audio upload request/response messages using the pinned VOT schema. Unknown fields are skipped; malformed/truncated data is rejected. Nested audio-chunk envelope has an exact byte fixture.

Added generic HMAC-SHA256 using the existing `sha2` dependency. RFC 4231 test vector passes. No key material or credentials are embedded or logged. This is a primitive only: there is no key provisioning or signing-header integration yet.

Validation: `cargo test --locked vot::` PASS (13/13); `cargo check --locked` PASS (13 existing warnings); targeted rustfmt applied to both VOT files; `git diff --check` PASS. The codec remains under the parent test-only module, so production builds/runtime are unaffected. No network calls or media transfers were made.

Important limitation: current tests validate schema-aligned wire structure and local fixtures, not live Yandex interoperability. Do not claim a working VOT provider. Next: inspect CLI chunk metadata/final-chunk rules, then implement bounded yt-dlp stdout chunking with existing download settings and cancellation. Do not upload anything.



## 2026-11-26 — Native provider, audio uploader and translation loop milestone

This section supersedes earlier statements above that the project had only a test-only state machine or no provider/network implementation. The earlier statements were accurate at their timestamps; local implementation has since advanced. It does **not** mean the feature is enabled in the app or live-verified.

### Code added / changed

- `Cargo.toml`: added opt-in `native-vot` feature; `default = []` remains unchanged.
- `src/main.rs`: compiles the VOT module under `cfg(test)` or `feature = "native-vot"` only.
- `src/vot/proto.rs`: protobuf wire codec for session create, translation request/response and audio upload request/response; HMAC-SHA256 and Vtrans signed header helpers.
- `src/vot/audio.rs`: bounded yt-dlp stdout producer, minimum chunk size 5,295,308 bytes, maximum configured chunk size 16 MiB, single-chunk lookahead, bounded channel, separate bounded stderr tail, Windows process-tree cancellation, serial upload and retries.
- `src/vot/provider.rs`: injectable Yandex client, direct shared-app HTTP transport, signed session, translation and audio PUT requests, status mapping, active-ID validation, `TranslationProvider` implementation and bounded blocking orchestration.
- `src/api/http.rs`: feature/test-gated binary POST/PUT helper on the app's shared HTTP agent, with per-request timeouts and capped response body.
- `src/vot.rs`: final-chunk count validation and upload-state callback integration.

### Configuration and data handling

- Direct API origin defaults to `https://api.browser.yandex.ru`; optional override: `STREAMTUBE_VOT_API_ORIGIN`.
- Historical snapshot as of 2026-11-26 (superseded 2026-11-27): the client key was environment-only. Current behavior uses the public HMAC constant from FOSWLY/vot.js config with `STREAMTUBE_VOT_CLIENT_KEY` as an optional override.
- Component version pinned in the adapter: `26.11.1.1124`.
- The adapter does not call the VOT worker or media-proxy and does not enable Lively Voice/OAuth.
- The source YouTube URL and original audio bytes are sent to direct Yandex endpoints if an explicit caller invokes the provider. No application UI/startup caller exists yet.
- `translate_video_with_audio` is blocking; call only from a blocking/background executor, never from GPUI. It limits polling and uploads source audio at most once for an `AUDIO_REQUESTED` response.
- No client key value should be written to logs or docs. Never log session secrets, signed headers, raw audio or source URL query strings.

### Verification

On 2026-11-26:
- Targeted rustfmt check for changed Rust files: PASS.
- Default `cargo check --locked`: PASS.
- Opt-in `cargo check --locked --features native-vot`: PASS.
- `cargo test --locked vot::`: PASS, 26 passed, 0 failed.
- `git diff --check`: PASS (only LF-to-CRLF working-copy notices for text files).
- Mock end-to-end test covers session create → translation request → `AUDIO_REQUESTED` → audio PUT → repeat translation request → `FINISHED`. All HTTP responses are local mock fixtures.

### Still not implemented / verified

- No live Yandex request/session, source URL submission, media upload, worker call or real endpoint interoperability test was performed.
- No UI, persisted opt-in, privacy/recipient disclosure, language controls, user-facing cancellation or error display.
- No translated-audio download or libmpv track/mixer integration. Runtime DLL `libmpv-2.dll` remains missing from `third_party\\mpv`.
- Full repository `cargo test --locked` and Windows playback validation remain pending after this milestone.
- No commit, push or PR; no upstream write.

Next: finish libmpv track-list/async command support and offline playback tests, then implement explicit opt-in/recipient disclosure. Do not send any real video URL/audio until those gates and user approval are satisfied.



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

## 2026-11-26 — libmpv track discovery and audio-mix adapter milestone

This addendum supersedes earlier handoff statements that libmpv track integration had not yet been implemented. Low-level adapter code is now present and unit-tested, but real engine playback is still blocked by the missing matching DLL.

### Implemented in \`src/player/mpv.rs\`

- Added owned \`MpvTrack\` values parsed from \`mpv_node\` \`track-list\` maps. The parser copies strings/IDs/flags out of temporary event data and guards null map keys/arrays.
- Added \`track-list\` property observation, a thread-safe snapshot and readiness flag so an external track cannot be confused with the initial unobserved snapshot.
- Added unique high-bit command reply IDs, pending oneshot waiter map and \`MPV_EVENT_COMMAND_REPLY\` routing. The ID counter uses atomic checked increment; immediate libmpv command failure removes the waiter. mpv shutdown fails pending waiters instead of leaving them pending.
- Added plain-HTTPS-only external audio URL validation, async \`audio-add\`, a background/blocking helper to await command reply and find the newly-added audio track ID, and \`audio-remove\` by ID.
- Added \`build_translation_mix_graph\`, with actual mpv track IDs in \`[aidN]\`, validated gains, normal \`amix\`, optional voice sidechain compression/ducking, plus set/clear graph and cleanup helper (clear graph, then remove translated track).
- All blocking wait helpers are documented for a blocking/background executor only; never call from GPUI.

### Validation

- \`cargo test --locked player::mpv::\`: PASS, 13 passed, 0 failed. Covers C-node track parsing/copy, invalid node root, command reply routing/error/shutdown, HTTPS URL validation, track delta selection, blocking reply wait/timeout, mix graph generation and gain/track-ID validation.
- Default \`cargo check --locked\`: PASS.
- Opt-in \`cargo check --locked --features native-vot\`: PASS.
- Full \`cargo test --locked\`: **116 passed, 0 failed, 25 ignored**.
- \`git diff --check\`: PASS; only LF-to-CRLF worktree notices for text files.

### What is not verified

- Matching \`libmpv-2.dll\` is still absent from \`third_party\\mpv\`; no real mpv engine was loaded for audio-add, track-list event timing, graph activation or cleanup. The 13 targeted tests do not validate live C ABI/event behaviour.
- Pause, seek, speed, buffering, reload, stop, end-file cleanup, sync/drift and actual audio output remain untested.
- No controller/UI integration, persisted opt-in, consent notice, recipient/data disclosure, cancellation owner or language/gain controls exist. The provider and mpv adapter are not called at startup or from UI.
- No live Yandex session, source URL submission, worker use or original audio upload was performed.

Next: obtain and verify the exact compatible \`libmpv-2.dll\`, then build an isolated runtime test harness for track-list / audio-add / \`lavfi-complex\` / cleanup. After that, implement disabled-by-default UI/consent and background-executor ownership. Do not perform live Yandex or media transfers without explicit approval and recipient/data disclosure. No commit, push, PR or upstream writes.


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


## 2026-11-27 — Native VOT player UI integration and final feature build

### Current state

The native VOT integration has advanced beyond the previous A/V milestone. This is the current handoff; older sections above are historical and are superseded where they describe the UI/provider integration as absent.

- Player menu entry: **AI voice-over (Yandex)**, feature-gated by `native-vot`.
- Before processing, the user sees a confirmation naming `api.browser.yandex.ru`, the exact YouTube video URL, conditional yt-dlp source-audio extraction/upload, and the translated audio URL that mpv will load.
- The confirmation captures the video ID; the controller rejects execution if the active video changed.
- Provider work runs on GPUI's blocking executor. Stop/video change cancels the job and removes the translated track/mix.
- VOT jobs share a mutex gate and a shared active-track slot. This serializes graph ownership and prevents a stale cancelled worker from clearing a replacement job's mix graph.
- Current target language follows the app UI language. Mix parameters are original gain 0.22, translated gain 1.0, sidechain ducking enabled.
- The feature is opt-in; default features remain empty.

### Current upstream protocol configuration

Inspected the current public `FOSWLY/vot.js` main-branch sources using the GitHub repository connector on 2026-11-27:
- `packages/shared/src/data/config.ts`: component version `26.11.1.1124`, current User-Agent, HMAC config and package version `3.2.5`.
- `packages/shared/src/secure.ts`: HMAC-SHA256 body signature and Vtrans token format.
- The Rust adapter's component version and User-Agent match that config.
- The public HMAC constant is now pinned as a built-in protocol default. `STREAMTUBE_VOT_CLIENT_KEY` remains an optional override for upstream rotation. It is a public client constant, not a user OAuth credential.
- Source: https://github.com/FOSWLY/vot.js/blob/main/packages/shared/src/data/config.ts
- API origin defaults to `https://api.browser.yandex.ru`; optional override `STREAMTUBE_VOT_API_ORIGIN`.
- No worker/media-proxy or OAuth/Lively Voice.

### Verification after cancellation ownership and key configuration changes

- `cargo check --locked --features native-vot`: PASS.
- `cargo test --locked --features native-vot -- --quiet`: **116 passed, 0 failed, 29 ignored**.
- `cargo build --locked --features native-vot`: PASS; executable rebuilt at `target\debug\streamtube.exe`.
- Earlier in this integration session, default `cargo check --locked` and `cargo test --locked` passed before the latest feature-gated job-lock/key-default edits. Re-run default checks if making further cross-feature changes.
- Locale JSON: 10 locales parsed, 844 keys each.
- `git diff --check`: PASS.
- Four manual libmpv runtime tests passed separately: local track/mix/cleanup; muted WASAPI; low-volume WASAPI pause/seek/speed/resume/reload/stop; synthetic A/V on muted WASAPI with 30 avsync samples and max absolute offset 33.3 ms.

### Important limits / next steps

- No live Yandex session, translation request, source URL submission, audio upload, worker request or user-media transfer has been performed. Offline/mock tests do not prove live endpoint interoperability.
- Do not start a live Yandex test without a separate explicit approval for the exact video/data transfer, even though the UI now contains the consent gate.
- The built executable contains the feature-gated menu and integration; it is ready for local UI/build inspection. Actual voice-over output still depends on successful live Yandex interoperability.
- Remaining: add persistent opt-in and target-language/gain controls; test rendered video + WASAPI on the real desktop surface, buffering/network stalls, cancellation and long-duration stability.
- No commit, push, PR or upstream write.


## Continuity verification — 2026-11-27 12:46 +03

### Filesystem / Git state rechecked

- `git branch --show-current`: `feature/native-vot`.
- `git rev-parse HEAD`: `60ba2443fa0afef9f5a33c4dae80f1ab97edf7e6` (same local base commit recorded previously).
- Remotes: `origin=https://github.com/Cutieboy/Stream-Tube-Desktop.git`; `upstream=https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop.git`.
- Worktree: 17 tracked files modified and 9 untracked files (including the four canonical project docs, the protocol research note and VOT source modules). Branch status shows no ahead/behind count relative to `origin/feature/native-vot`.
- `git diff --check`: exit 0. Only Git LF→CRLF working-copy notices were emitted for three text files; no whitespace errors.
- No commit, push, PR or upstream write. Do not commit without explicit user approval.

### Build artifact and protocol configuration

- Current feature EXE verified on disk: `target\debug\streamtube.exe`, 46,207,488 bytes, SHA-256 `4309B3E910AD79EB4AB69329C0A30502E5417FD5F5EB381E37E7B4E3D233F9B3`, timestamp 2026-11-27 12:16:28.
- `STREAMTUBE_VOT_CLIENT_KEY` was checked at Process, User and Machine scopes: absent in all three. This is not a blocker: current provider code uses the pinned public HMAC constant by default; this environment variable is an optional override only. Do not request or invent a private key.
- Rust/Cargo toolchain: rustc 1.98.0; cargo 1.98.0.
- The live Yandex session-create probe is confirmed in the application transport. It sent only a random UUID and module identifier; it did not send a video URL or audio.

### Current blockers / exact continuation point

1. No explicit user approval yet for a specific live video URL and possible source-audio upload. Do not invoke translation/audio upload until the user has seen the disclosure and explicitly approved the exact test.
2. Live translation request, `AUDIO_REQUESTED`, chunk upload, polling, final audio retrieval and actual translated-track playback remain unverified against Yandex.
3. Add persistent opt-in and dedicated target-language/gain/progress controls.
4. Verify rendered video + WASAPI on the real desktop surface, network stalls, cancellation during active playback and long-duration A/V drift.
5. Keep `native-vot` opt-in; no startup calls, worker/media-proxy, or OAuth/Lively Voice.

### Recovery note

At the start of the continuity session, Remote Desktop Commander reported both Mechrevo devices Offline (last seen 52h / 119h). UPA scheduled-task and listener inspection showed all three existing services already Running/listening on 57860, 8768 and 8766. CognitiveOS subsequently became callable and read/write verification succeeded. No tunnel or bridge was restarted; do not start duplicates.

The previous chat contains many skipped/truncated messages. Where chat claims conflict with this filesystem checkpoint, prefer the current source, Git state and canonical documents. In particular, the earlier claim that a user-supplied `STREAMTUBE_VOT_CLIENT_KEY` was required is superseded: it is optional, and the live session-create smoke test already passed using the built-in public protocol configuration.


## Latest continuation checkpoint — 2026-11-27 13:38 +03

- [CONFIRMED] Reconnected to the existing Mechrevo workspace through CognitiveOS-Mechrevo. Windows 11 IoT Enterprise LTSC, build 26100. UPA `system_info` / `run_command` calls timed out in this session; no tunnel restart or second tunnel was attempted. CognitiveOS PowerShell execution is working.
- [CONFIRMED] Git remains on `feature/native-vot`, HEAD `60ba2443fa0afef9f5a33c4dae80f1ab97edf7e6`, origin is the Cutieboy fork and upstream is the original repository. Worktree is intentionally dirty: 17 tracked modified files and 7 untracked paths (24 porcelain entries); no reset/stash/checkout/commit/push/PR performed. `git diff --check` exit 0.
- [CONFIRMED] Default `cargo check --locked` and feature `cargo check --locked --features native-vot` both pass. The targeted offline mock `audio_requested_translation_uploads_then_poll_reaches_ready` passes 1/1. The exact live `live_yandex_session_create_smoke` regression passes 1/1 through `AppHttpTransport`; it creates a session with a random UUID/module identifier only. A first filter invocation selected zero tests and is not counted as a test result.
- [CONFIRMED] The live session-create test sent no YouTube URL, translation request, original audio, chunk upload, worker request or user media. No user-media transfer occurred in this checkpoint.
- [CONFIRMED] `native-vot` remains opt-in (`default = []`). Existing feature EXE still exists at `target\debug\streamtube.exe` (46,207,488 bytes; SHA-256 `4309B3E910AD79EB4AB69329C0A30502E5417FD5F5EB381E37E7B4E3D233F9B3`); it was last built 2026-11-27 12:16:28 and was not rebuilt in this checkpoint.
- [CONFIRMED] UI source shows the provider is invoked only from the per-video confirmation callback; confirmation is bound to the expected video ID. Controller cancels on stop/video replacement and serializes graph ownership. Four manual libmpv tests from the prior checkpoint are not repeated.
- [BLOCKED] Live translation creation necessarily transmits a real YouTube URL and related request metadata. If Yandex responds `AUDIO_REQUESTED`, the next phase additionally transmits original audio chunks to `api.browser.yandex.ru`. Both remain blocked until explicit approval for one exact test video and the possible audio transfer. The in-app confirmation is not a substitute for this separate chat approval.
- Next safe action: prepare/execute only local tests and code review until the user names and approves the exact test video and possible audio upload. After approval, run one controlled live request, inspect returned status and destination host without logging secrets, then proceed to upload only within that approved scope.


## Full regression follow-up — 2026-11-27

- [CONFIRMED] Re-ran the full default test suite: **117 passed, 0 failed, 33 ignored**. Re-ran the full `native-vot` feature suite: **117 passed, 0 failed, 33 ignored**.
- [CONFIRMED] `cargo build --locked --features native-vot` exited 0. Cargo reported the existing target as up to date; EXE remains 46,207,488 bytes with SHA-256 `4309B3E910AD79EB4AB69329C0A30502E5417FD5F5EB381E37E7B4E3D233F9B3` and original last-write timestamp 2026-11-27 12:16:28.
- [CONFIRMED] Final `git diff --check` exit 0. No source-code edits were made in this continuation; only canonical documentation was appended. Worktree remains uncommitted.
- The 33 ignored tests in each suite include manual/live tests; they were not run by the full suite. The four previously completed manual libmpv tests were not repeated. No video URL, translation request, source audio, chunk upload or user media was sent.


## Automatic Russian voice-over implementation — 2026-11-27 14:31 +03

- User requirement is now authoritative: auto-translate all playback-ready videos with detected original audio language other than Russian; skip Russian; target always `ru`; no per-video confirmation. User explicitly authorized automatic URL transfer to Yandex and conditional source-audio chunk upload when `AUDIO_REQUESTED` is returned.
- `Cargo.toml`: `default = ["native-vot"]`; `--no-default-features` remains supported.
- `src/vot.rs`: added conservative language gate (`ru` / `ru-RU` skip; `en-US` / `fr` translate; unknown is not guessed).
- `src/player/controller.rs`: playback-ready trigger, per-video deduplication, yt-dlp language fallback when StreamInfo is unknown, target `ru`, match original mpv audio track by language, and wait for mpv tracks to become ready. Stop/video changes cancel and clean up.
- `src/player/view.rs`: removed per-video confirmation; idle row displays automatic Russian mode, active row offers cancel.
- Live provider test for user video `L3YkPyaQCKc` passed; translation ID `500722718`, audio host `vtrans.s3-private.mds.yandex.net`, 30.23 s. Follow-up test loaded the returned Yandex URL as external track ID 2 in pinned libmpv, activated the mix graph, then removed track and graph: PASS. These live tests were temporary test-only harnesses and have been removed from source.
- Local regression: default `cargo check --locked` PASS; language gate test PASS; full default suite 118 passed / 0 failed / 33 ignored; `cargo check --locked --no-default-features` PASS; `git diff --check` PASS. Default EXE built and canonical documentation reread. Actual GPUI UI/WASAPI test remains for user validation.


## 2026-11-28 — Audio Mixer design approved; upstream 1.0.1 discovered

- [CONFIRMED] User approved the Native VOT Audio Mixer design: quick presets + advanced independent controls, Smart Ducking, fixed reduction, linked volume, optional Audio Booster; no second audio player and no new Yandex request for mixer changes.
- [CONFIRMED] Design: `docs/superpowers/specs/2026-11-28-native-vot-audio-mixer-design.md` (status Approved by user). Implementation plan: `docs/superpowers/plans/2026-11-28-native-vot-audio-mixer.md` (five serial tasks: settings/model, mpv graph, controller live reconfiguration, GPUI UI/locales, runtime/regression/build/docs). The plan has not yet been approved for execution; user has not selected execution method.
- [CONFIRMED] Local worktree is in an unfinished merge of upstream v1.0.0: HEAD `d0187d2b8ee9d44df33b24c34187b6657917e69b`, MERGE_HEAD `7da65e55ae5a6d4c56b1df4df5e0ec57c65ba69e`; only conflict was `src/player/view.rs` and it was resolved while preserving VOT retry UI and upstream 1.0.0 menu. This merge is not committed.
- [CONFIRMED] The 1.0.0 merged tree passed `cargo check --locked` and full serial suite reported 152 passed / 0 failed / 38 ignored. The feature code itself is not yet updated for the mixer.
- [CONFIRMED] Safe `git fetch upstream` revealed upstream main at `30182085588a60f6d9251c42491d7c6990a782ac` (tag v1.0.1). New commits after v1.0.0: `ab315cf` player regressions/UI refactor, `5e7cdb5` version/package bump, `3018208` release merge. The player refactor materially changes `src/player/view.rs`, `controller.rs`, and `mpv.rs` and fixes several 1.0.0 regressions. This is newer than the current local merge base.
- [CONFIRMED] Remote refs were not changed by the fetch: origin/main remains `7da65e5`; origin/feature/native-vot remains `d0187d2`. No push, commit, PR or upstream write.
- [DECISION REQUIRED] Recommend finishing the base upgrade to upstream v1.0.1 before implementing the mixer, because 1.0.1 refactors exactly the player files the mixer will modify. Await user choice/plan review before altering the merge state.
- [NEXT] Confirm whether to advance local feature branch from v1.0.0 to v1.0.1; then update implementation plan's base and ask for plan approval/execution method. Preserve the in-progress merge until a verified recovery/continuation is selected.

## 2026-11-28 — Upstream v1.0.1 sync and Russian fork README

- [CONFIRMED] Local `feature/native-vot` now includes upstream v1.0.1. Merge commits: v1.0.0 `e1f4e58788654be99f7df09d145feba5d4885c29`, v1.0.1 `99a3c6c6a7f55e54f16822b5a2011d9e0fc4ba99`. The latter has parents v1.0.0 merge and upstream main `30182085588a60f6d9251c42491d7c6990a782ac`; no rebase/force push.
- [CONFIRMED] Validation on merged v1.0.1 + Native VOT: `cargo check --locked` PASS; MPV focused tests 13 passed / 4 ignored; VOT focused tests 29 passed / 5 ignored; full serial suite 152 passed / 0 failed / 38 ignored; `cargo check --locked --no-default-features` PASS; `cargo build --locked` PASS; `git diff --check` PASS.
- [CONFIRMED] EXE: `target\\debug\\streamtube.exe`, 48,991,744 bytes, timestamp 2026-11-28 09:53:01 local; SHA-256 `2967ED34FC612D259F44A27F6F2A2411C4B9B65A4EE7F74412BD9F29160516C6`.
- [CONFIRMED] Fork default branch `main` fast-forwarded to upstream v1.0.1 `3018208`. Feature branch published with Native VOT and v1.0.1 base; after README synchronization its head is `88cd781210ab764eb2f04fa6884b78a8f2d98594`. No writes to the original upstream repository; no PR.
- [CONFIRMED] Public README updated in both fork branches in Russian. It explains the fork is independent/unofficial, summarizes Native VOT differences, states that the mixer is planned/not implemented, and discloses Yandex video URL/metadata and conditional source-audio processing. Default main README blob SHA `e41ff03f4187719d9454c0e42d4c0c298738ee55`; feature README blob SHA `9cfb86d43385933ebf18b3c16a67150314a16cf0`.
- [PENDING MANUAL GITHUB SETTING] Repository short Description field is still in English: `Native YouTube client for Windows in Rust, with SponsorBlock, DeArrow and Return YouTube Dislike built in`. GitHub connector exposes repository metadata read but no update-repository-description action. Suggested Russian Description: `Русскоязычный форк Stream Tube для Windows и Linux: нативный клиент YouTube на Rust/GPUI с SponsorBlock, DeArrow и Return YouTube Dislike. В экспериментальной ветке — автоматическая русская AI-озвучка (Yandex Native VOT); микшер озвучки в разработке.`
- [CONFIRMED] Five project continuity docs and `docs/superpowers/` mixer spec/plan remain uncommitted in the local working tree. Preserve them; do not use broad Git staging. No mixer implementation has started.
- [NEXT] Manually edit repository About → Description using the proposed Russian text. Then continue approved Native VOT mixer plan on top of v1.0.1; plan path `docs/superpowers/plans/2026-11-28-native-vot-audio-mixer.md`.

## 2026-11-29 — Follow-up: quality reload / Smart Mix / live voices

- Confirmed: pinned Windows libmpv reproduces `EndFile error=loading failed` when `loadfile replace` is issued while Native VOT `lavfi-complex` and an external translation track are active. Exact local WAV fixture, no network/user media.
- Confirmed workaround: `cleanup_translation_audio_blocking()` (clear graph, remove translation track) followed by replacement load passes on the same pinned DLL.
- New controller change: `load_current()` now routes active/pending VOT through `begin_vot_safe_reload()`. It cancels the token, waits for the VOT worker lock, obtains graph lock, drains any late-created translated track, waits for graph/track cleanup and original `aid` restoration, then resumes load only if `load_serial` and video ID still match. Cleanup errors abort reload and report an error rather than risking silent playback.
- Mixer update change: active graph updates now wait for mpv command acknowledgement on a blocking worker. Revisions ensure only the newest slider/preset update may initiate fallback cancellation after a command failure.
- Validation: `cargo check --locked --features native-vot` PASS; `cargo check --locked --no-default-features` PASS; controller mixer tests, mixer model tests, UI mixer tests PASS; pinned libmpv track/mix/cleanup runtime test PASS.
- Muted WASAPI runtime diagnostic with local original+translation WAV: graph parsed by FFmpeg, `[wasapi]` AO opened, `PlaybackRestart=true`, `time-pos` advanced, no EndFile errors. This confirms graph/device startup, not audible PCM or user's YouTube track mapping.
- Smart Mix silent-on-user-stream remains unproven. Need instrument actual source/translation audio IDs, `aid`, selected flags, command reply and real output; do not claim fixed based on local fixture.
- Live Voices: *(Superseded: initially not implemented at this checkpoint; subsequent 2026-11-29 follow-up section below implemented `use_lively_voice` setting and protobuf flag; real server response remains unverified).*
- No temporary diagnostic tests remain. `git diff --check` PASS. Only source change is `src/player/controller.rs` plus the four canonical docs. Installed EXE unchanged: SHA-256 `25E8C481AE1B979A349E316C2E8E27253FD44FA0CF0CC53B16A8FD0366BE1BD6`.
- Next: add a persistent controller reload-interleaving regression test, then validate the new build on the real YouTube video with VOT active. Instrument Smart Mix track IDs and audible output. (Live Voices implementation detailed below). Do not install without approval.


## 2026-11-29 — Full validation and release artifact

- Full serial test suite: `cargo test --locked --features native-vot -- --test-threads=1` — **172 passed, 0 failed, 38 ignored**.
- Release build: `cargo build --locked --release --features native-vot` — PASS; artifact `target/release/streamtube.exe`, 43,509,248 bytes, 2026-11-29 15:55:06 local; SHA-256 `518B11AAD0319F385F5AE15ABC34BAF453D217C7759C743F4ABE515165E2B5A7`.
- Installed EXE remains unchanged: 43,497,984 bytes; SHA-256 `25E8C481AE1B979A349E316C2E8E27253FD44FA0CF0CC53B16A8FD0366BE1BD6`.
- `git diff --check` PASS; scan confirms no temporary diagnostic test identifiers remain.
- `cargo fmt --all -- --check` reports extensive pre-existing formatting differences throughout unrelated repository files. Do not run whole-repo formatting because that would create unrelated changes. New controller code is formatted consistently with adjacent project style.
- No install, commit, push or PR performed. Remaining validation: persistent regression test for controller reload interleavings; real YouTube Smart Mix audible output/track mapping; Live Voices provider implementation.


## 2026-11-29 — Native VOT release installed and launch verified

- User explicitly authorized installation. Replaced only `D:\Programs\Stream Tube\streamtube.exe` with the release build from `target\release\streamtube.exe`.
- Pre-install executable copied to `D:\Programs\_Backups\Stream Tube_2026-11-29_pre-native-vot-install\streamtube.exe` and SHA-256 verified: `25E8C481AE1B979A349E316C2E8E27253FD44FA0CF0CC53B16A8FD0366BE1BD6`.
- Installed EXE SHA-256 verified after replacement: `518B11AAD0319F385F5AE15ABC34BAF453D217C7759C743F4ABE515165E2B5A7` (43,509,248 bytes).
- Launch smoke test PASS: process `streamtube` (PID 39036) remained running after 6 seconds from the installed path. This verifies process startup only, not real YouTube playback, audible Native VOT, Smart Mix audibility or Live Voices.
- No DLLs, user data, settings, or other installation files were intentionally changed. No commit, push or PR.
- Next validation: user should test `https://youtu.be/XSVMmPcnjBQ` in the installed app and report whether Russian voice-over is audible and whether quality switching / Smart Mix work.


## 2026-11-29 — Live Voices integration and Smart Mix diagnostics

### Upstream VOT research

- Studied `ilyhalight/voice-over-translation` source: `src/core/translationHandler.ts`, `src/components/SegmentedButton/VoicePopover.tsx`, `src/components/SegmentedButton/SegmentedButton.tsx`, `src/VideoHandler.ts`, `src/stores/settings.ts`, and `src/ui/translationCommands.ts`.
- Upstream distinguishes Standard Voices and Live Voices. Live is requested using the Yandex `useLivelyVoice` flag; it is not a separately downloadable audio product. Upstream setting is `useLivelyVoice`, default false. The source's VideoHandler permits Live for Russian response language. The translation handler retries with Standard only when the server explicitly indicates ordinary voices are available; auth failures are not treated as voice-unavailability fallback.
- Upstream sends source audio only when Yandex replies `AUDIO_REQUESTED`; a `READY` response already provides an audio URL. The client uses `bypass_cache=false` (does not ask to bypass Yandex translation cache). Previously tested video `XSVMmPcnjBQ` returned `READY`; no audio upload was required in that tested request.

### Native VOT implementation changes

- Added persistent setting `vot_use_lively_voice`, default false (Standard Voices), with a mixer-menu toggle applying to future translation requests.
- Passed the setting through `TranslationRequest` into protobuf field 18 (`use_lively_voice`). Parsed response field 10 (`is_lively_voice`) and propagated it through provider/job result state.
- Added fallback to Standard only for the upstream explicit message indicating ordinary voice availability. Auth-required and network failures do not trigger silent fallback.
- Added protocol/provider regression tests: Live request field/value, response flag parsing/propagation, fallback eligibility and non-fallback for auth/network errors.
- All 10 locale JSON files are valid and have identical key sets: 939 keys per locale.

### Smart Mix diagnosis / mitigation

- Reproduced active-playback graph switching using pinned libmpv and generated local WAV tracks with PCM output. Switched Smart Mix (sidechaincompress) → Balanced while playing; output contained 1,920,000 bytes and 959,200 non-zero samples. Generic live graph replacement did not silence this synthetic fixture.
- This does NOT reproduce the real YouTube/Yandex silence. Root cause remains unconfirmed.
- Hardened graph request ordering: after acquiring the graph lock, an obsolete mixer revision is now discarded before its MPV command is submitted. This prevents an older asynchronous update from overwriting a newer UI selection.
- After graph acknowledgement, debug output now records original/translation track IDs, selected/external flags, language and app mute state; no audio URLs or audio payloads are logged. This is intended to diagnose the real playback case.

### Validation and artifact

- Full serial native-vot suite: **174 passed, 0 failed, 38 ignored**.
- Focused VOT suite: **31 passed, 0 failed, 5 ignored**.
- `cargo check --locked --features native-vot`: PASS.
- `cargo check --locked --no-default-features`: PASS.
- All locale JSON parsed; parity 10 × 939; `git diff --check`: PASS.
- Release build PASS: `target/release/streamtube.exe`, 43,556,352 bytes, SHA-256 `C1570E3DC4AFED56EBAFBF3F6700D47ADD2A3B51A9C2A698833BDCC1FD60039E` (2026-11-29 17:03 local).
- This build is NOT installed. Installed EXE remains the prior version (SHA-256 `518B11AAD0319F385F5AE15ABC34BAF453D217C7759C743F4ABE515165E2B5A7`). No installation, commit, push or PR was performed.

### Remaining

- User playback is required to capture the real track-list/mute snapshot immediately after Smart Mix activation and confirm whether sound returns.
- Live Voices has been wired and locally protocol-tested but not yet verified against a live Yandex response/account. Setting affects the next translation; it does not re-request the current video's voice-over.
- The Yandex cache behavior is respected by `bypass_cache=false`; no guarantee is made that every video already has a cached translation. Source-audio upload remains conditional on `AUDIO_REQUESTED`.

## 2026-11-29 — Safe playback/VOT diagnostics (second diagnostic build)

- User authorized standing permission for code changes, rebuilds and reinstallations.
- Added persistent safe diagnostic events to `%APPDATA%\StreamTube\diagnostics\playback-diagnostics.log` for language gate/fallback, VOT provider stages, external mpv track addition (sanitized failure category), graph activation, original track snapshot, audio-only/quality toggles, `vid` mode, loadfile result, FileLoaded and PlaybackRestart track snapshots.
- No signed URLs, tokens, cookies, audio payloads or media URLs are logged.
- First diagnostic log showed Yandex READY twice; one external track add failed, a later add succeeded and the mix graph reached active state. Later attempts failed to identify the original audio track. Actual audibility remains unverified.
- Validation: `cargo check --locked --features native-vot` PASS; serial tests **174 passed / 0 failed / 38 ignored**; `cargo check --locked --no-default-features` PASS; release build PASS; `git diff --check` PASS.
- Installed diagnostic EXE SHA-256 `14CC683FFBAB10B52536641978698F9C39F579AD585596EC704813AA96F360F8`, 43,630,592 bytes. Backup of prior binary: `D:\Programs\_Backups\Stream-Tube_2026-11-29_diag2-preinstall_2026-11-29_21-27-01\streamtube.exe`.
- Next: real user test on `XSVMmPcnjBQ`, including Audio only ON/OFF once; inspect appended persistent log before changing playback code.


## Latest continuation — 2026-11-29
The latest fix in `src/vot.rs`, `src/player/controller.rs`, and `src/player/view.rs` preserves Yandex's actual Live Voices response flag and makes the voice-style toggle restart an active/in-flight VOT job without reloading the video. The existing cancellation path owns graph reset, external-track removal, and original-track restoration; the worker lock serializes the replacement. Build/test results: native VOT `cargo check` passed; native VOT tests passed (174/0/38). Do not claim Smart Mix sync is fixed: repeated `lavfi-complex` graph replacement remains a candidate cause and needs real playback verification. Installed EXE has not been replaced by this change.

Installation completed 2026-11-29 22:34: release binary from this worktree copied to `D:\Programs\Stream Tube\streamtube.exe`; SHA256 `A8DA42BBD4659C0BC88D7D7161491733164C08D57365E065E4D6D623B4367F45` (43,575,808 bytes). Backup: `D:\Programs\_Backups\Stream-Tube_2026-11-29_voice-switch-fix_2026-11-29_22-34-12\streamtube.exe`. App launched as PID 34876. Still outstanding: validate actual Live Voices audio and long-run A/V sync, especially after Smart Mix slider/preset changes. Do not report sync defect resolved yet.

## 2026-11-30 — Markdown formatting cleanup
Fixed malformed heading boundaries where headings were concatenated to preceding list items or text in `TASKS.md`, `CURRENT_STATUS.md`, and `CHANGELOG.md`. Completed repository-wide scan verifying all Markdown files have proper heading separation and zero remaining concatenated boundaries.

## 2026-12-01 — VOT failed-response translation_id handling fix
- `playback-diagnostics.log` showed `lively_voice=true` failing with `Возникла ошибка при переводе, попробуйте позже` and `VOT translation response omitted its translation ID`.
- Fixed `src/vot/provider.rs` so `status == 0` responses with empty `translation_id` are not rejected before `reply_from_translation`, preserving Yandex's error message and `should_fallback_to_standard` evaluation.
- Added `failed_response_without_translation_id_preserves_message`; full serial tests PASS (175/0/38); release build PASS (`5419BB9A638137FED56D62CC9DE0022590F3C8E130F9260F35428B6CDFCBB314`).
- Installed to `D:\Programs\Stream Tube\streamtube.exe` (backup in `D:\Programs\_Backups\Stream-Tube_2026-12-01_provider-error-fix\streamtube.exe`); launch verified (PID 51328).
- Note: `src/player/controller.rs` still has the prior uncommitted mixer scheduling changes from the 2026-11-30 checkpoint.


## 2026-11-30 — Mixer scheduling / responsiveness checkpoint

### Current implementation

- Worktree: `D:\Develop\Stream-Tube-Desktop-integration`, branch `integration/upstream-1.0.2`, base HEAD before this change `b4c159e45263583e016693585799875189080421`.
- Only source file modified in this checkpoint: `src/player/controller.rs`.
- Slider Change events now update preview only; Release applies the mpv graph once.
- Mixer graph command is enqueued under `vot_graph_lock`, but the 5-second acknowledgement wait occurs after releasing the lock. This prevents a pending graph reply from holding the lock while the UI attempts cancellation.
- Cancellation and safe reload increment `vot_mixer_revision`; safe reload no longer takes `vot_graph_lock` on the GPUI thread.
- The cancellation path still briefly takes the graph lock to enqueue cleanup commands. The lock is no longer held by ordinary mixer updates while awaiting mpv.
- No `amix` duration/dropout change, no `aresample=async`, no Yandex request, no source-audio upload, no application install, no commit/push/PR.

### Evidence and limitations

- mpv source at commit `6a981983120a7008d206bfd754837749ab8ea128`: changed `lavfi-complex` graph text can trigger `issue_refresh_seek(MPSEEK_EXACT)`. FFmpeg `amix` derives output PTS from input 0 and mixes other inputs from sample FIFOs. These make graph replacement a credible risk, not a proven root cause for this app.
- The synthetic pinned-libmpv A/V fixture passed with max absolute A/V sync 33.3 ms, but it does not exercise active graph replacement or the real YouTube/Yandex path.
- The pinned-libmpv local external-track mix/cleanup fixture passed. The full suite passed 174/0/38 ignored; focused VOT controller tests passed; cargo check, release build and git diff check passed.
- Candidate EXE: `target/release/streamtube.exe`, 43,576,320 bytes, SHA-256 `B89EFD8E38CDE10B3BE90AC82C884C6EB15303A80A2EB5016966E781F4ECE639`. Not installed.
- Installed EXE was observed as SHA-256 `58CADB127EBF70E3E15E4D0FB75EAF02E2E7A8EB2330360C29D6E94924D4A77B`, 43,575,808 bytes, last-write 2026-11-30 17:04. Its provenance is unknown; do not overwrite it.

### Next action

Obtain explicit user approval for a new Yandex request using the exact test video `XSVMmPcnjBQ` and for conditional source-audio upload if Yandex returns `AUDIO_REQUESTED`. Then run one controlled playback, inspect the sanitized diagnostics and decide whether a timestamp-alignment change is justified. Until then, preserve both worktrees; primary `feature/native-vot` remains 23 dirty/untracked entries and 10 commits behind origin.

## 2026-12-01 — Upstream v1.0.3 integration
- Merged official upstream `v1.0.3` (`b8d90756bdae746beab42f2589f218772f0f13b7`) into `integration/upstream-1.0.2` at commit `16863e4`.
- Backup branch `backup/pre-1.0.3-2026-12-01` points to `a73f434`.
- All Native VOT, Live Voices, Smart Mix, and `vot_reload_retry` features are preserved; full serial suite passed **185/0/39**.

## 2026-12-01 — Deep Technical Audit (Read-Only): Native VOT vs. Reference Extension
- **Branch / HEAD:** `integration/upstream-1.0.2` at `1d0667b4179917e60059510dd07f82486a1bb7a2` (upstream `v1.0.3` integrated).
- **Key findings:**
  1. `upload_audio_requested_video` (`src/vot/provider.rs:522`) is unused dead code, but `AUDIO_REQUESTED` IS reachable inline inside `translate_video_with_audio` (`src/vot/provider.rs:628-657`).
  2. `YtDlpAudioStream` is a valid desktop equivalent to the extension's browser-only `SABR`/`WEB_ABR`/`WEB_MSE_PROXY` strategies, but lacks structured chunk/stage diagnostics.
  3. `should_fallback_to_standard` (`src/vot/provider.rs:553`) is too narrow (`"обычная озвучка"` only), causing `lively_voice=true` failures with `"Возникла ошибка при переводе, попробуйте позже"` to abort without falling back to Standard Voices; `used_lively_voice` is also not surfaced to UI.
  4. `mpv` loads Yandex's translated audio URL directly via `audio-add` (`src/player/mpv.rs:1183`), bypassing the app's `ureq` HTTP/proxy/IPv4 stack.
- **Next:** Await user approval before implementing the remediation plan.

## 2026-12-01 — Corrective Source-Level Comparison (Read-Only)
- Inspected actual reference files from `ilyhalight/voice-over-translation` (`master`): `src/audioDownloader/strategies/webAbr.ts`, `src/audioDownloader/index.ts`, `src/audioDownloader/strategies/index.ts`, `src/core/translationHandler.ts`.
- **Correction to prior audit:** `isLivelyVoiceUnavailableError` in `translationHandler.ts:487-494` uses the exact same `msg.toLowerCase().includes("обычная озвучка")` check as `should_fallback_to_standard` in `src/vot/provider.rs:553-555`. That fallback is NOT a divergence.
- **`YtDlpAudioStream` vs. `webAbr.ts` / `audioDownloader/index.ts`:** Both use 5,295,308-byte min chunks with one-chunk lookahead for final `amount`. Reference caches completed chunks (`completedAudioCache`) for same-video retries and uses browser `SABR`/`WEB_ABR`/`WEB_MSE_PROXY`; our `YtDlpAudioStream` spawns `yt-dlp -f ba[language^=...]/ba -S lang,+size,+br` without cross-retry chunk caching.
- **`mpv` networking:** Unverified as a root cause without a live same-URL comparison.

## 2026-12-02 — Controlled Standard Voices Live Run (No Code Changes)
- Set `vot_use_lively_voice = false` in `%APPDATA%\StreamTube\settings.json`, backed up and cleared `playback-diagnostics.log`, and launched `D:\Programs\Stream Tube\streamtube.exe` (PID 41520) with `https://youtu.be/5zb2DTOSzDM`.
- Observed in `playback-diagnostics.log`:
  - `[playback-diag] load_current audio_only=false quality=2160 stream_kind=adaptive source=tv-account`
  - `[playback-diag] mpv_vid_set=auto audio_only=false`
  - `[playback-diag] loadfile=queued audio_only=false stream_kind=adaptive`
- `file_loaded`, `playback_restart`, `request_built`, `provider_request=started`, `AUDIO_REQUESTED`, `audio_ready`, and `mpv audio-add` did **not** occur within 25 seconds (the 2160p adaptive stream did not reach `FileLoaded`). Those downstream stages remain **UNVERIFIED** in this run.

## 2026-12-02 — mpv Playback & 1080p Standard Voices Verification (No Code Changes)
- Inspected `src/player/mpv.rs`: handles `EV_FILE_LOADED` (8), `EV_PLAYBACK_RESTART` (21), `EV_END_FILE` (7); does not subscribe to `EV_START_FILE` or `EV_LOG_MESSAGE`.
- Controlled test with `default_quality = 1080` on `https://youtu.be/5zb2DTOSzDM` (restoring `default_quality = 2160` afterward) **succeeded end-to-end** within 15s:
  - `file_loaded` → `playback_restart` → `request_built (effective_lively_voice=false, saved_lively_voice=false)` → `provider_request=audio_ready` → `external_track_add=ready` → `mix_graph=active` → `pipeline=active` → `tracks=[... id=2 type=audio lang=ru external=true selected=true]`.
- Confirms the previous 25s stall was **Category A** (the 2160p adaptive stream had not yet reached `FileLoaded`), not an mpv event-handling bug or VOT pipeline failure.

## 2026-12-02 — VOT Mode-Switching Failure Investigation (Read-Only)
- **Confirmed root cause (Standard Voices failing after Live Voices failure):**
  - In `src/player/view.rs:2862`, the `vot-live-voices` click handler only calls `player.start_vot_translation(&video_id, cx)` when `if player.vot_status().is_some()`.
  - When Live Voices fails (`src/player/controller.rs:1985`), `player.vot_status` is cleared to `None`.
  - Switching back to Standard Voices updates `vot_use_lively_voice = false`, but `player.vot_status().is_some()` is `false`, so `start_vot_translation` is **never called** and no new translation request is dispatched.
- **Live Voices failure:** Previously observed in `playback-diagnostics.log` as Yandex returning `status == 0` (`Возникла ошибка при переводе, попробуйте позже`).
- **Interactive UI reproduction:** Not driven via GUI automation in this session (source-level trace + prior log evidence).

## 2026-12-02 — Fix VOT Mode-Switching After Failed Translation
- **Source changes:**
  - `src/player/controller.rs`: Added `Player::on_vot_voice_style_changed(&mut self, cx: &mut Context<Self>)` which checks `self.playback_ready` and `self.video` (instead of `vot_status().is_some()`) and calls `self.start_vot_translation(&video_id, cx)`.
  - `src/player/view.rs`: Updated `vot-live-voices` `.on_click` handler to call `player.on_vot_voice_style_changed(cx)`.
- **Validation:** `cargo test --locked --features native-vot -- --test-threads=1` PASS (all 185 tests); `cargo build --locked --release --features native-vot` PASS.
- **Remaining:** Interactive `Standard → Live → Standard` UI click verification in the installed app.

## 2026-12-02 — Live Voices Failure Root Cause Confirmed (`status=7` / `SESSION_REQUIRED`)
- Reproduced Live Voices request on `https://youtu.be/5zb2DTOSzDM` with diagnostic instrumentation in `src/vot/provider.rs`:
  - `http_status=200, status=7, is_lively_voice=true, has_url=false, message=None, translation_id=""`.
- **Conclusion:** Yandex explicitly returns `status = 7` (`SESSION_REQUIRED`) for Live Voices when no authenticated Yandex OAuth session is present. Because `translation_id` is empty on `status=7`, `request_translation` (`src/vot/provider.rs:275`) bailed with `VOT translation response omitted its translation ID` before `reply_from_translation` could map `7 => "Yandex requires an authenticated session for this translation"`.

## 2026-12-02 — Live Voices Authentication Requirements (Read-Only)
- Inspected `ilyhalight/voice-over-translation`: `src/core/translationAuthError.ts`, `src/stores/account.ts`, `src/modules/auth/window.ts`, `src/core/translationHandler.ts`.
- **Mechanism:** The reference extension uses an explicit **Yandex OAuth `apiToken`** (`votClient.provider.apiToken`), obtained via `openAuthWindow()` (`createAuthLink()`) or manual token entry—**not** browser cookies.
- **Handling `status=7` (`SESSION_REQUIRED`):** `getTranslationAuthErrorKind` maps `status=7` to `"account-required"` (no token) or `"session-expired"` (token present → `deleteAccount` + `openAuthWindow()`).
- **Our gap:** `YandexVotClient` (`src/vot/provider.rs`) only uses anonymous `/session/create` + HMAC signing and has no `apiToken` / OAuth support.
- **Desktop feasibility:** Reusing external browser cookies is unnecessary and insecure; desktop integration would require an explicit Yandex OAuth `apiToken` flow. Whether Yandex also requires account-level eligibility (e.g., Yandex Plus) is UNVERIFIED.

## 2026-12-02 — Yandex OAuth Investigation & Minimal Desktop Design (Read-Only)
- Inspected `src/modules/auth/yandex.ts` in `ilyhalight/voice-over-translation`:
  - Uses OAuth 2.0 Authorization Code + **PKCE (`S256`)** (`response_type=code`, `code_challenge`, `code_challenge_method=S256`, `state`, `force_confirm=1`). **No `client_secret`**.
  - Token exchange: `POST` `grant_type=authorization_code` with `code`, `client_id`, `redirect_uri`, `code_verifier`.
  - Expiration: `expires_in` stored as timestamp; no refresh token—expired/`SESSION_REQUIRED` clears account and re-prompts OAuth.
  - Manual token entry (`VOTYandexToken`) is also supported.
- **Desktop design:** Loopback HTTP listener (`127.0.0.1:<port>`) or manual token paste, Windows Credential Manager (via `windows`/`keyring` or DPAPI-protected store), `api_token: Option<String>` on `YandexVotClient`, and `SESSION_REQUIRED` (`status=7`) handling distinguishing `account-required` vs `session-expired`.

## 2026-12-02 — Final OAuth & `@vot.js/core` Protocol Verification (Read-Only)
- Verified `@vot.js/core` (`^3.2.5`) in `FOSWLY/vot.js/packages/core/src/providers/yandex.ts`:
  - `apiTokenHeader` (`lines 71-80`): `Authorization: OAuth <apiToken>`.
  - Applied in `translateVideo` (`lines 178-182`) **only** to `/video-translation/translate` (creation + polling) when `useLivelyVoice == true`; not sent on `/session/create` or `/video-translation/audio`.
- Verified `src/modules/auth/consts.ts`:
  - `YANDEX_AUTH_CLIENT_ID = "1666fbe22f3749c581002a4f97b2592d"`
  - `YANDEX_AUTH_URL = "https://oauth.yandex.ru/authorize"`
  - `YANDEX_AUTH_TOKEN_URL = "https://oauth.yandex.ru/token"`
  - `YANDEX_AUTH_REDIRECT_URI = "https://oauth.yandex.ru/verification_code"`
- Minimum Rust changes: add `api_token: Option<String>` to `YandexVotClient`, send `Authorization: OAuth <token>` on `/video-translation/translate` when `request.use_lively_voice == true`, and add PKCE OAuth / manual token storage + `status=7` handling.

## 2026-12-02 — Final OAuth Implementation Specification (Read-Only)
- **Callback mechanism:** `https://oauth.yandex.ru/verification_code` displays the verification `code` on-screen and includes `?code=...&state=...` in the URL. A loopback `127.0.0.1` redirect is **not** compatible with `YANDEX_AUTH_CLIENT_ID` (`1666fbe22f3749c581002a4f97b2592d`).
- **Safest minimal Windows implementation:**
  1. Open `https://oauth.yandex.ru/authorize` with PKCE (`S256`) + `state` in the system browser.
  2. User copies the displayed verification `code` (or callback URL) into Stream-Tube Desktop Settings, which exchanges `code` + `code_verifier` at `https://oauth.yandex.ru/token` (or user pastes an OAuth `access_token` directly).
  3. Store `{ token, expires_unix_ms }` securely in Windows Credential Manager / DPAPI.
  4. Inject `Authorization: OAuth <token>` in `YandexVotClient::request_translation` **only** when `request.use_lively_voice == true`.

## 2026-12-02 — Yandex OAuth MVP (PKCE + DPAPI + Header Isolation)
- Added `src/vot/oauth.rs` (wired via `src/vot.rs`):
  - Authorization Code + PKCE (`S256`) using `YANDEX_AUTH_CLIENT_ID = "1666fbe22f3749c581002a4f97b2592d"` and `YANDEX_AUTH_REDIRECT_URI = "https://oauth.yandex.ru/verification_code"`.
  - `parse_callback_input` accepts either a raw verification code or full callback URL (validating `state` when URL is supplied).
  - `exchange_code` / `exchange_code_with_post` exchanges `code` + `code_verifier` at `https://oauth.yandex.ru/token`.
  - Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`) encrypted storage in `vot_oauth.dpapi` (never plaintext `settings.json` or logs).
- Updated `src/vot/provider.rs`:
  - `YandexVotClient` loads `api_token` from DPAPI storage in `from_environment()` and injects `Authorization: OAuth <token>` **only** into Live Voices (`/video-translation/translate` when `use_lively_voice == true`), never into `/session/create`, `/video-translation/audio`, or Standard Voices.
  - `status == 7` (`SESSION_REQUIRED`) is mapped cleanly without bailing on empty `translation_id`.
- Verified: `cargo test --locked --features native-vot vot::` PASS (37 passed, 0 failed, 5 ignored); `cargo build --locked --release --features native-vot` PASS.
- Remaining: Settings UI wiring for "Sign in with Yandex (Live Voices)" / verification-code input and live end-to-end test with a real Yandex account.

## 2026-12-02 — Yandex OAuth Settings UI & `status=7` Lifecycle
- Wired `vot_oauth_section` in `src/ui/pages/settings.rs` (`Section::Player`):
  - **Sign in with Yandex** opens `authorize_url` in system browser (`cx.open_url`).
  - Input accepts verification code or full callback URL (`parse_callback_input`), exchanges on `blocking(...)` via `exchange_code`, saves via DPAPI `save_token`.
  - **Sign out** immediately clears `vot_oauth.dpapi` (`clear_token()`).
- Updated `src/vot/provider.rs`:
  - `YandexVotClient::from_environment()` recreates the client per translation request with the latest DPAPI token.
  - `reply_from_translation_with_auth` handles `status == 7` (`SESSION_REQUIRED`): clears DPAPI token when `has_api_token == true` ("session expired") vs. "requires signing in" when `false`; neither triggers Standard Voices fallback.
- Added `status_7_distinguishes_missing_token_from_expired_token_and_never_falls_back`.
- `vot::` tests PASS; `cargo build --locked --release --features native-vot` PASS. Live Voices E2E with a real Yandex account remains unverified.

## 2026-12-02 — Final Static Audit of Yandex OAuth Implementation
- Updated `src/ui/pages/settings.rs` status label from `"Signed in to Yandex (Live Voices enabled)"` to `"Signed in to Yandex"` so token presence does not imply guaranteed Live Voices availability.
- Verified:
  - UI refreshes via `cx.notify()` on login, sign-out, and app restart (`load_valid_token()`).
  - No `access_token`, `code`, or `code_verifier` is written to logs or plaintext `settings.json` (DPAPI `vot_oauth.dpapi` only).
  - Standard Voices never requires OAuth and never receives `Authorization: OAuth <token>`.
  - Corrupt DPAPI data, expired tokens, failed exchanges, and `status == 7` are handled cleanly without Standard Voices fallback.
- `vot::` tests PASS; `cargo build --locked --release --features native-vot` PASS. Live Voices E2E with a real Yandex account remains unverified.
