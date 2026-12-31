# Current Status — Stream Tube Native VOT

## Milestone A — Server-Side `/video-translation/cache` Preflight — 2027-01-01

- **Implemented:** `/video-translation/cache` protobuf codec (`src/vot/proto.rs`) and fail-soft preflight (`src/vot/provider.rs`) after L1 local cache miss.
- **Schema verified (`FOSWLY/vot.js` `yandex.proto`):** `VideoTranslationCacheRequest` (`url=1`, `duration=2`, `language=3`, `responseLanguage=4`), `VideoTranslationCacheResponse` (`default=1`, `cloning=2`), `VideoTranslationCacheItem` (`status=1` where `0=finished`, `2=waiting`, `3=error`, `remainingTime=2`, `message=3`, `unknown0=4`, `flags=5`).
- **Behavior:** `default` and `cloning` are evaluated independently; OAuth header is attached only when `use_lively_voice` is `true`; errors/missing fields fall through to normal `/video-translation/translate`. Always follows up with `/video-translation/translate` for the actual URL/job ID.
- **Tests:** `cargo test --locked --features native-vot vot::` (**61 passed; 0 failed; 5 ignored**).
- **Scope:** Milestones B and C not started. Real-account OAuth / Live Voices E2E remains unverified.

## Upstream v1.2.5 Integration & Deployment — 2027-01-01

- **Upstream integrated:** `v1.2.5` (`7659f82c0049508d3b0b163b58c862e2bb99acc2`) merged into `integration/upstream-1.0.7` (previous head `5f60862a29192bb4b64e541d65638c329dacb442`).
- **Conflicts resolved:** `README.md`, 15 locale JSON files (merged to 1067 keys each), `src/player/controller.rs`, `src/player/view.rs`, `src/store.rs`. `Cargo.toml`, `src/main.rs`, `src/player/proxy.rs`, and `src/ui/pages/settings.rs` auto-merged cleanly.
- **Checks:** `cargo check --locked --no-default-features` PASS, `cargo test --locked --features native-vot -- --test-threads=1` (**371 passed, 0 failed, 55 ignored**), `cargo build --release --locked --features native-vot` PASS.
- **Deployed:** `D:\Programs\Stream Tube\streamtube.exe` (46,016,512 bytes, SHA-256 `D0FE93DB3D0573A980312F448F7AB50519BA49C8736F93D2A50F9F6F14445ACC`), verified running (PID 46896).
- **Permanent workflow:** After every source-code change, check the latest stable upstream release first, integrate it when newer, rebuild our fork with Native VOT, and deploy the fresh build over `D:\Programs\Stream Tube`.
- **Remaining:** Real-account Yandex OAuth / Live Voices E2E verification (`L3YkPyaQCKc`). GitHub Actions remains disabled on the fork.

## Native VOT Optimization — 2026-12-27

- **Branch / baseline:** `integration/upstream-1.0.7` (PR #1 Draft), based on `04d156ad9244705f9b8e88ead19e34b5fc2b4f56`.
- **Implemented (Objectives 1 & 2):**
  - Adaptive polling in `src/vot/provider.rs` + `Retry-After` parsing in `src/api/http.rs`: 10s default (was 30s), 1–15s adaptive clamp from `remaining_time`, respects server `Retry-After` (1–60s), max 2 consecutive transient HTTP `429`/`503` retries.
  - 30-min in-memory translation cache + per-key singleflight deduplication in `src/vot/cache.rs`, wired via `src/vot.rs`, with live-cache eviction in `src/vot/oauth.rs` and mpv load-failure invalidation in `src/player/controller.rs`.
- **Investigated (Objective 3):** Active YouTube audio stream reuse blocked by `hls_only = true` (`info.audio.clear()`) on default `visionos`/`ios` path, `android_vr` ~1 MB cutoff, `tv` warmup delay, `libmpv` opacity, and 2.20× audio size penalty (`L3YkPyaQCKc`: `249-20` = 1,905,392 B vs `251-20` = 4,187,408 B; `yt-dlp` cold start 1,531 ms, format resolve 8,077 ms). Retained `YtDlpAudioStream`. See `docs/vot/INTEGRATION_NOTES.md`.
- **Remaining:** Real-account Yandex OAuth / Live Voices E2E verification (`L3YkPyaQCKc`).

## Upstream v1.2.0 Integration — 2026-12-25

- **Canonical GitHub branch:** `Cutieboy/Stream-Tube-Desktop` (`integration/upstream-1.0.7`, PR #1 Draft).
- **Upstream integrated:** `Avaneesh-Inamdar/Stream-Tube-Desktop` `v1.2.0` (`293562d6122cd546f651748ca5001fde9b291d4e`).
- **Previous head:** `0203676bd2a0acb75ca6cf468fd3eb90240900e5`.
- **Preserved local features:** Native VOT, Smart Mix (`vot_mixer`), `vot_reload_retry`, Yandex OAuth 2.0 (PKCE S256 + DPAPI + Live-only header isolation), `default = ["native-vot"]`, and both proxy regression tests (`unknown_length_with_a_failed_upstream_probe_is_502`, `unknown_length_with_an_empty_upstream_response_is_502`).
- **Locale parity:** 15 JSON locale files in `src/i18n/locales/`, 1038 keys each.
- **Verified checks:**
  - `cargo check --locked --no-default-features`: PASS
  - `cargo test --locked --features native-vot -- --test-threads=1`: **329 passed, 0 failed, 51 ignored**
  - `cargo build --locked --release --features native-vot`: PASS
- **Remaining:** Real-account Yandex OAuth / Live Voices E2E verification (authorized video ID `L3YkPyaQCKc`); 53 post-`v1.2.0` commits on `upstream/main` left for a separate update.

## Upstream v1.0.7 + Yandex OAuth MVP + GitHub Migration — 2026-12-14

- **Canonical GitHub branch:** `Cutieboy/Stream-Tube-Desktop` (`integration/upstream-1.0.7`).
- **Upstream integrated:** `Avaneesh-Inamdar/Stream-Tube-Desktop` `v1.0.7` (`0d2435f680fdab078aab4e2c4e7e40e348a2b82d`).
- **Preserved local features:** Native VOT, Smart Mix (`vot_mixer`), `vot_reload_retry`, and Yandex OAuth MVP (`src/vot/oauth.rs`, `src/ui/pages/settings.rs`, `src/vot/provider.rs`) restored from `stash@{0}`.
- **Locale parity:** 15 JSON locale files in `src/i18n/locales/`, 1009 keys each (`ar.json`, `es-419.json`, `pl.json`, `pt.json`, `vi.json` synced to 1009 keys).
- **Verified checks:**
  - `cargo check --locked --features native-vot`: PASS
  - `cargo check --locked --no-default-features`: PASS
  - `cargo test --locked --features native-vot -- --test-threads=1`: **300 passed, 0 failed, 50 ignored**
  - `cargo build --locked --release --features native-vot`: PASS
- **Remaining:** Real-account Yandex OAuth / Live Voices E2E verification; `D:\Programs\Stream Tube\streamtube.exe` preserved.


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


Updated: 2026-11-27 14:31 +03

## State

**Native VOT is enabled by default and automatic Russian voice-over is implemented.** When playback becomes ready, Stream Tube checks the detected original audio language; Russian videos are skipped, while non-Russian videos are sent to Yandex without a per-video confirmation. If Yandex returns `AUDIO_REQUESTED`, the client automatically extracts and uploads source audio. Translation target is always Russian, independent of UI language. Stop/video changes cancel work and clean the translated track. The user explicitly authorized this data flow.

- Repository: `Cutieboy/Stream-Tube-Desktop`
- Workspace: `D:\Develop\Stream-Tube-Desktop`
- Branch: `feature/native-vot`
- Base HEAD: `60ba2443fa0afef9f5a33c4dae80f1ab97edf7e6`; working changes remain uncommitted.
- `origin` is the fork; `upstream` is the original repository.
- No commit, push, PR or upstream write.

## Implemented

- `src/vot.rs`: provider-neutral request/state machine, chunk sequencing, translation-ID checks, cancellation and final-chunk validation.
- `src/vot/proto.rs`: protobuf encoding/decoding for session, translation and audio requests; HMAC-SHA256 and signed Vtrans headers.
- `src/vot/audio.rs`: bounded yt-dlp stdout streaming, one-chunk lookahead, bounded stderr drain, process-tree cancellation, app-configured downloader/proxy/IPv4 and serial retries.
- `src/vot/provider.rs`: direct Yandex client, session cache, translation/audio requests, status mapping, bounded polling and `AUDIO_REQUESTED` audio upload orchestration.
- `src/api/http.rs`: feature/test-gated binary POST/PUT helper using the shared app HTTP agent and response-size/time limits.
- `src/player/mpv.rs`: owned track-list snapshots, async command-reply routing, HTTPS external audio add/remove, added-track ID discovery, mix graph and cleanup.
- `src/player/controller.rs`: playback-ready language gate, yt-dlp metadata fallback, automatic Russian translation, original-track matching, GPUI blocking-executor integration, cancellation and serialized active-track ownership.
- `src/player/view.rs`: automatic-mode status row; while a translation is active, the row offers cancellation. No per-video confirmation is shown.
- `src/i18n/locales/*.json`: matching message keys across all 10 locales; non-Russian locales use English fallback strings.

## Yandex protocol configuration

- Direct API origin: `https://api.browser.yandex.ru`; optional override: `STREAMTUBE_VOT_API_ORIGIN`.
- Component version: `26.11.1.1124`.
- User-Agent matches the current public `FOSWLY/vot.js` configuration.
- The current public HMAC constant is pinned from `packages/shared/src/data/config.ts` in `FOSWLY/vot.js` (upstream config reports package version 3.2.5). `STREAMTUBE_VOT_CLIENT_KEY` remains an optional override for key rotation; it is not required for the default build.
- Source: https://github.com/FOSWLY/vot.js/blob/main/packages/shared/src/data/config.ts
- No OAuth, worker or media-proxy routing is used. *(Note: Lively Voice setting and protocol support was added on 2026-11-29; see section below).*

## Automatic data flow

The user explicitly authorized automatic processing of all non-Russian videos. At playback-ready, the client reads `StreamInfo.original_language`; if absent, it queries yt-dlp metadata. It does not guess from the title or interface language. Russian videos are skipped. For other detected languages, the app sends the YouTube URL to `api.browser.yandex.ru`; if Yandex returns `AUDIO_REQUESTED`, yt-dlp streams original audio and the client uploads bounded chunks. No worker or media-proxy route is configured. The translated audio URL is loaded into mpv.

The target language is fixed to `ru`. Mixing currently uses original gain 0.22, translated gain 1.0 and sidechain ducking. The menu item is informational while idle and offers cancellation while a translation is active.

## Pinned libmpv runtime

- Source of truth: `.github/workflows/windows.yml`.
- Release: `shinchiro/mpv-winbuild-cmake` tag `20261111`.
- Archive SHA-256: `273c079b11ea5575822f972756f4c9a71149a5c10130353abeb8586738938452`.
- DLL version: `v0.42.0-38-gbcde6b93c`; SHA-256: `88504ee5560942a955405e99dfb5971368e4cf851321f36565bf2a667271db1b`.
- Local DLL: `third_party/mpv/libmpv-2.dll` (ignored by Git).

## Historical verification before automatic mode — 2026-11-27 (superseded)

| Check | Result |
|---|---|
| `cargo check --locked --features native-vot` | PASS after controller job-serialization change |
| `cargo test --locked --features native-vot -- --quiet` | PASS: 117 passed, 0 failed, 33 ignored |
| `cargo build --locked --features native-vot` | PASS; `target\debug\streamtube.exe`, 46,207,488 bytes; SHA-256 `4309B3E910AD79EB4AB69329C0A30502E5417FD5F5EB381E37E7B4E3D233F9B3` |
| Default `cargo check --locked` | PASS |
| Default `cargo test --locked` | PASS: 117 passed, 0 failed, 33 ignored |
| Locale JSON parse/key parity | PASS: 10 files, 844 keys each |
| Live Yandex session-create smoke test | PASS via `AppHttpTransport`; random UUID + module only; no media |
| Targeted rustfmt for `src/vot*.rs` modules | PASS |
| `git diff --check` | PASS; only line-ending normalization notices |
| Four manual real-libmpv runtime tests | PASS: track/mix/cleanup, muted WASAPI, low-volume WASAPI lifecycle, synthetic A/V + 30 avsync samples (max 33.3 ms) |

The manual mpv tests use local generated WAV/MP4 fixtures. The yt-dlp smoke test extracted one public video to memory only. The live Yandex session-create smoke test passed through the app HTTP transport after fixing URL normalization; it sent only a random UUID and module identifier. No video URL, source audio, translation request, audio upload, worker call or user-media transfer has been sent.

## Historical remaining gates (superseded by automatic-mode work below)

1. Signed session-create is verified through the application's own HTTP transport. Translation creation, `AUDIO_REQUESTED` audio upload, polling and `FINISHED` response handling still need live validation.
2. Do not send a real video URL or audio until the user explicitly approves the exact test/video after seeing the in-app disclosure.
3. Add persistent opt-in, dedicated target-language and gain controls, richer progress, and clearer error categories.
4. Verify rendered video + WASAPI synchronization on the actual desktop surface, network buffering/stalls, cancellation during active playback and long-duration stability.
5. No commit, push, PR or upstream write without separate approval.

## Historical safety constraints (superseded by the user's explicit automatic-mode authorization)

- Keep `native-vot` disabled by default.
- No provider call at app startup.
- No URL/audio transfer before per-video confirmation.
- Never log the public HMAC value, session secret, signed headers, raw media or URL query values.
- Keep worker/media-proxy and OAuth out of this direct-provider path. *(Lively Voice support added 2026-11-29).*
- Do not run global `cargo fmt`; pre-existing repository formatting drift exists. Format/check changed VOT files selectively.


## Continuity checkpoint — 2026-11-27 12:46 +03

- Re-read project README, canonical handoff/status/tasks/changelog/VOT integration notes, global `D:\Develop\PROJECTS_INDEX.md`, global `D:\Develop\AGENT_RULES.md` §17 and the canonical tool registry `D:\Develop\Cognitive Bridge\CHATGPT_TOOL_ROUTING.md`. The assumed path `D:\Develop\CHATGPT_TOOL_ROUTING.md` does not exist; the actual registry is in the Cognitive Bridge folder.
- Current Git: branch `feature/native-vot`; HEAD `60ba2443fa0afef9f5a33c4dae80f1ab97edf7e6`; origin is Cutieboy fork; upstream is Avaneesh-Inamdar original. 17 tracked modified files + 9 untracked files; no commit/push/PR.
- `git diff --check` exit 0. Only LF→CRLF notices for `docs/vot/INTEGRATION_NOTES.md`, `src/api/http.rs`, `src/player/mpv.rs`.
- Feature EXE: `target\debug\streamtube.exe`, 46,207,488 bytes, SHA-256 `4309B3E910AD79EB4AB69329C0A30502E5417FD5F5EB381E37E7B4E3D233F9B3` (2026-11-27 12:16:28).
- Verification recorded by the latest completed project run: default and feature `cargo check --locked` PASS; both full suites 117 passed, 0 failed, 33 ignored; feature build PASS; locale parity 10 × 844; four manual pinned-libmpv tests PASS; live signed Yandex session-create through AppHttpTransport PASS with random UUID/module only.
- `STREAMTUBE_VOT_CLIENT_KEY` absent at Process/User/Machine scopes. Not a blocker: built-in public HMAC constant is the default; environment variable is optional override only.
- No video URL, source audio, translation request, chunk upload, worker call or user media was sent. Live session-create is not evidence that translation/upload works.
- Remaining gates: explicit approval for exact live test video/data transfer; live translation/upload/poll/download; persistent opt-in; language/gain/progress controls; actual desktop-rendered A/V, network-stall/cancel and long-duration tests.
- Remote Desktop Commander initially reported Mechrevo Offline; UPA listeners were already healthy on 57860/8768/8766 and CognitiveOS recovered without restart. No duplicate tunnel started.


## Latest verified checkpoint — 2026-11-27 13:38 +03

- **Machine:** Windows 11 IoT Enterprise LTSC, build 26100. CognitiveOS-Mechrevo is operational. UPA MCP calls timed out in this session; no tunnel restart or duplicate tunnel was started.
- **Git:** `feature/native-vot`, HEAD `60ba2443fa0afef9f5a33c4dae80f1ab97edf7e6`; origin Cutieboy fork, upstream Avaneesh-Inamdar original. Worktree intentionally dirty: 17 tracked modified files + 7 untracked paths (24 status entries). No Git mutation. `git diff --check` PASS.
- **Current code verification:** default and `native-vot` `cargo check --locked` PASS. Offline mock pipeline test `audio_requested_translation_uploads_then_poll_reaches_ready` PASS (1/1). Live `live_yandex_session_create_smoke` PASS (1/1) through `AppHttpTransport`; random UUID + module only.
- **Privacy boundary:** no real video URL, translation request, source audio, audio chunks, worker call or user media sent. Live translation remains blocked pending explicit approval for one exact test video and possible original-audio upload.
- **Feature:** `native-vot` remains disabled by default. Existing feature EXE remains 46,207,488 bytes, SHA-256 `4309B3E910AD79EB4AB69329C0A30502E5417FD5F5EB381E37E7B4E3D233F9B3`; last build 12:16:28 +03, not rebuilt during this checkpoint.
- **Source review:** UI calls `start_vot_translation` only from the per-video confirmation callback; controller rejects video-ID mismatch, cancels on stop/video change and serializes VOT jobs/track ownership. Previous four manual libmpv runtime tests remain valid and were not repeated.
- **Next:** wait for explicit approval of a specific test video and possible audio upload; until then continue with isolated local/mock checks only. See `TASKS.md` for the live-test sequence.


## Full regression follow-up — 2026-11-27

- Default `cargo test --locked -- --quiet`: **117 passed, 0 failed, 33 ignored**.
- Feature `cargo test --locked --features native-vot -- --quiet`: **117 passed, 0 failed, 33 ignored**.
- `cargo build --locked --features native-vot`: exit 0; Cargo reported the target up to date. Existing EXE unchanged: 46,207,488 bytes; SHA-256 `4309B3E910AD79EB4AB69329C0A30502E5417FD5F5EB381E37E7B4E3D233F9B3`; last write 2026-11-27 12:16:28.
- Final `git diff --check`: PASS. The full suites skipped their 33 ignored tests; four prior manual libmpv tests were not repeated. No live video URL, translation request or source-audio upload.


## Latest automatic-mode checkpoint — 2026-11-27 14:31 +03

- `native-vot` is part of Cargo defaults. Automatic trigger runs when playback becomes ready; `ru` is skipped; other known languages are sent to Yandex; unknown metadata triggers yt-dlp metadata fallback; unknown after fallback is skipped rather than guessed.
- Target language fixed to `ru`. No per-video confirmation. `AUDIO_REQUESTED` upload is handled by the existing automatic provider orchestration. Menu idle state is informational; active state offers cancellation.
- User-approved live video `L3YkPyaQCKc`: Yandex translation PASS (ID `500722718`, 30.23 s, audio host `vtrans.s3-private.mds.yandex.net`). A follow-up live integration test loaded that returned Yandex audio URL in pinned libmpv as external track ID 2 using a generated local WAV as the original track, activated the mix graph, then removed the track and graph: PASS.
- Automatic-mode local tests: language gate PASS; default full suite **118 passed, 0 failed, 33 ignored**; default `cargo check --locked` PASS; `cargo check --locked --no-default-features` PASS.
- Default EXE built: `target\\debug\\streamtube.exe`, 46,243,328 bytes, SHA-256 `A7E4CCB5306369A82F0F45F70DA2D8123036956EA0AE59E86405B6F647447830` (2026-11-27 14:31:40).
- User has confirmed the automatic trigger and voice-over work in the actual GPUI app. Remaining: verify a Russian control video is skipped, video-change cancellation remains clean, and the latest original-audio restoration fix works after disabling VOT.


## Latest verified checkpoint — 2026-11-27 15:06 +03

- [CONFIRMED] User reports automatic Russian voice-over works in the real app. Follow-up defect: disabling/cancelling VOT removed the translated track and graph but did not reliably reselect the original mpv audio track.
- [CONFIRMED] Root cause: `audio-add ... select` selected the external translated track. Clearing `lavfi-complex` and removing it did not guarantee that mpv restored the original `aid`.
- [FIXED] External track is now added with `audio-add auto`, avoiding an unnecessary selection switch. Controller stores the original audio track ID and explicitly selects it (`set aid <id>`) after graph reset/removal when VOT is disabled/cancelled. Failed mix setup also restores the original selection. Worker cancellation checks shared track ownership so it does not perform a late duplicate cleanup after the UI has already restored `aid`.
- [CONFIRMED] Real pinned-libmpv test `pinned_libmpv_loads_tracks_builds_mix_and_cleans_up` PASS. It verifies original track remains selected after `audio-add auto`, confirms graph/track cleanup alone does not select it, then verifies explicit `aid` selection restores the original track.
- [CONFIRMED] `cargo check --locked` PASS; full `cargo test --locked -- --quiet`: 118 passed, 0 failed, 33 ignored; `cargo build --locked` PASS; `git diff --check` PASS.
- [CONFIRMED] New EXE: `target\debug\streamtube.exe`, 46,243,840 bytes, SHA-256 `6CCC8B6BF8491FB8BE434EDDEC6C4111BCF55C2D3A9FDDD5C6B9EAA639E3488A`, last write 2026-11-27 15:06:31 +03.
- [PENDING USER VERIFICATION] Close the previous app instance, launch the new EXE, let VOT become active, then cancel it. Confirm original audio becomes audible again. No commit/push/PR.

## Upstream 0.7.7 integration + VOT restart control — 2026-11-27 22:22 +03

- [CONFIRMED] Developer's release tag v0.7.7-alpha points to 141a1d6. The latest upstream main is 6223dbcc4d9a3d1474b5a64e62b4deac1f06c5a3, including the release's Google watch-history sign-in fix and PR #265 safer startup database repair.
- [CONFIRMED] Fork origin/main was fast-forwarded from bdcab2590e96a15add4bcb8df794f0dc65f88d9b to upstream 6223dbcc. No force push. No push to upstream and no PR.
- [CONFIRMED] Local feature/native-vot contains VOT commit 5d521ec236d606d8f02f7ae901cbd6867570b2a3 and merge commit e223b1a2ed3dec63b5cc420a0d81f96ac3763b58 from upstream/main. Feature branch push to origin is pending.
- [FIXED] The VOT menu now shows **Restart voice-over** after cancellation when playback is ready and the original language is known to be non-Russian. It calls the existing controller start path; Russian/unknown-language cases remain non-actionable. Added translations to all 10 locale files.
- [CONFIRMED] User previously verified that the original audio returns after VOT is disabled. The new retry menu action is compiled but awaits manual UI verification.
- [CONFIRMED] cargo check --locked PASS; serial full test suite cargo test --locked -- --quiet --test-threads=1: **153 passed, 0 failed, 38 ignored**; cargo check --locked --no-default-features PASS; cargo build --locked PASS; pinned-libmpv pinned_libmpv_loads_tracks_builds_mix_and_cleans_up PASS; git diff --check PASS.
- [NOTE] A parallel full-suite invocation had one transient ConnectionReset in the upstream local TCP range-prefetch test. The isolated test passed and the complete serial suite passed.
- [CONFIRMED] Locale parity: 10 files × 891 keys, including Restart voice-over.
- [CONFIRMED] EXE: target\debug\streamtube.exe, 48,838,144 bytes, SHA-256 42BEB61F952F9598177B6178D7062CF371CB526FD05AB285A6E04BBFB54330A1, built 2026-11-27 22:18:06 +03.
- [PENDING] Push feature/native-vot to the fork origin, then have the user verify restart on a known non-Russian video: automatic VOT → Cancel voice-over → Restart voice-over.


## 2026-11-28 — Mixer design approved; implementation pending

- [CONFIRMED] Approved feature design is in `docs/superpowers/specs/2026-11-28-native-vot-audio-mixer-design.md`. It specifies Smart Mix, Fixed Reduce, Balanced and Translation Only presets; independent original/Russian gains; Smart Ducking; fixed reduction; volume link; optional Audio Booster up to 4×.
- [CONFIRMED] Implementation plan saved at `docs/superpowers/plans/2026-11-28-native-vot-audio-mixer.md`. Five tasks; no mixer source changes have been made. Plan approval and execution method are pending.
- [CONFIRMED] Current local Git state: branch `feature/native-vot`, HEAD `d0187d2b8ee9d44df33b24c34187b6657917e69b`, MERGE_HEAD `7da65e55ae5a6d4c56b1df4df5e0ec57c65ba69e` (unfinished merge of release v1.0.0). The single `src/player/view.rs` conflict is resolved. Merge is uncommitted.
- [CONFIRMED] 1.0.0 merged source passed `cargo check --locked`; full serial tests: 152 passed, 0 failed, 38 ignored.
- [CONFIRMED] Upstream has since advanced to v1.0.1 / main `30182085588a60f6d9251c42491d7c6990a782ac`. Commit `ab315cf` materially changes player UI/controller/mpv code and fixes 1.0.0 regressions. Current origin/main remains v1.0.0 at `7da65e5`; feature remote remains `d0187d2`.
- [DECISION REQUIRED] Recommended next step: finish/advance the local feature base to v1.0.1 before mixer implementation, then align the saved plan. No commit/push/PR or upstream write has occurred.

## 2026-11-28 — Upstream v1.0.1 sync and Russian fork README

- [CONFIRMED] Local `feature/native-vot` now includes upstream v1.0.1. Merge commits: v1.0.0 `e1f4e58788654be99f7df09d145feba5d4885c29`, v1.0.1 `99a3c6c6a7f55e54f16822b5a2011d9e0fc4ba99`. The latter has parents v1.0.0 merge and upstream main `30182085588a60f6d9251c42491d7c6990a782ac`; no rebase/force push.
- [CONFIRMED] Validation on merged v1.0.1 + Native VOT: `cargo check --locked` PASS; MPV focused tests 13 passed / 4 ignored; VOT focused tests 29 passed / 5 ignored; full serial suite 152 passed / 0 failed / 38 ignored; `cargo check --locked --no-default-features` PASS; `cargo build --locked` PASS; `git diff --check` PASS.
- [CONFIRMED] EXE: `target\\debug\\streamtube.exe`, 48,991,744 bytes, timestamp 2026-11-28 09:53:01 local; SHA-256 `2967ED34FC612D259F44A27F6F2A2411C4B9B65A4EE7F74412BD9F29160516C6`.
- [CONFIRMED] Fork default branch `main` fast-forwarded to upstream v1.0.1 `3018208`. Feature branch published with Native VOT and v1.0.1 base; after README synchronization its head is `88cd781210ab764eb2f04fa6884b78a8f2d98594`. No writes to the original upstream repository; no PR.
- [CONFIRMED] Public README updated in both fork branches in Russian. It explains the fork is independent/unofficial, summarizes Native VOT differences, states that the mixer is planned/not implemented, and discloses Yandex video URL/metadata and conditional source-audio processing. Default main README blob SHA `e41ff03f4187719d9454c0e42d4c0c298738ee55`; feature README blob SHA `9cfb86d43385933ebf18b3c16a67150314a16cf0`.
- [PENDING MANUAL GITHUB SETTING] Repository short Description field is still in English: `Native YouTube client for Windows in Rust, with SponsorBlock, DeArrow and Return YouTube Dislike built in`. GitHub connector exposes repository metadata read but no update-repository-description action. Suggested Russian Description: `Русскоязычный форк Stream Tube для Windows и Linux: нативный клиент YouTube на Rust/GPUI с SponsorBlock, DeArrow и Return YouTube Dislike. В экспериментальной ветке — автоматическая русская AI-озвучка (Yandex Native VOT); микшер озвучки в разработке.`
- [CONFIRMED] Five project continuity docs and `docs/superpowers/` mixer spec/plan remain uncommitted in the local working tree. Preserve them; do not use broad Git staging. No mixer implementation has started.
- [NEXT] Manually edit repository About → Description using the proposed Russian text. Then continue approved Native VOT mixer plan on top of v1.0.1; plan path `docs/superpowers/plans/2026-11-28-native-vot-audio-mixer.md`.

## Checkpoint 2026-11-29 — VOT reload follow-up

- Reproduced quality-switch failure on pinned libmpv: active VOT graph + external track followed by `loadfile replace` yields `loading failed` on generated local WAV.
- Verified cleanup-first sequence passes: await graph reset + external track removal + restore original `aid`, then replace file.
- Implemented safe reload preflight in `Player::load_current()` for active/pending Native VOT; waits for VOT job and graph locks, performs acknowledged cleanup, uses video ID/load serial guard, aborts reload visibly on cleanup failure.
- Active mixer graph updates now await mpv reply off the UI thread; stale revisions cannot trigger fallback after a newer slider/preset update.
- Checks PASS: `cargo check --locked --features native-vot`; `cargo check --locked --no-default-features`; controller mixer/model/UI focused tests; pinned libmpv runtime track/mix/cleanup test.
- Muted WASAPI + Smart Mix graph test PASS (local WAV only, mute=yes, volume=0): graph parsed, WASAPI AO opened, playback restarted and clock advanced. This is not audible output validation.
- Open: user-reported Smart Mix all-track silence not yet reproduced; must instrument real YouTube audio IDs/selection and output. *(Note: Live Voices was subsequently implemented in the 2026-11-29 follow-up section below; real audio output remains unverified).*
- Installed binary not modified; verified SHA-256 remains `25E8C481AE1B979A349E316C2E8E27253FD44FA0CF0CC53B16A8FD0366BE1BD6`.


## Checkpoint 2026-11-29 — Full suite and Release Build

- Full serial suite PASS: 172 passed / 0 failed / 38 ignored.
- Release Build PASS: `target/release/streamtube.exe`, 43,509,248 bytes, SHA-256 `518B11AAD0319F385F5AE15ABC34BAF453D217C7759C743F4ABE515165E2B5A7`.
- Installed EXE unchanged: SHA-256 `25E8C481AE1B979A349E316C2E8E27253FD44FA0CF0CC53B16A8FD0366BE1BD6`.
- `git diff --check` PASS; no temporary diagnostic test code remains.
- Formatting check: whole-repo `cargo fmt --all -- --check` fails on widespread existing formatting differences across unrelated files; no bulk formatting was applied.
- Not installed; no commit/push/PR.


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


## 2026-11-29 — VOT voice-switch correction
- `crate::vot::translate_video` now returns both the translated audio URL and Yandex's actual `used_lively_voice` flag; the controller logs requested vs. actual mode without exposing the URL.
- Switching Live Voices / Standard Voices while a VOT request or track is active now cancels the prior job, cleans its track through the existing serialized ownership path, and starts a replacement on the current stream (no video reload).
- Validation: `cargo check --locked --features native-vot` PASS; `cargo test --locked --features native-vot -- --test-threads=1` PASS (174 passed, 0 failed, 38 ignored).
- Not yet validated: audible Live Voices output and long-run A/V sync after mixer graph changes. The mixer still reapplies `lavfi-complex`; no claim that Smart Mix drift is fixed until playback testing confirms it.

- Release build installed to `D:\Programs\Stream Tube\streamtube.exe` on 2026-11-29 22:34; SHA256 `A8DA42BBD4659C0BC88D7D7161491733164C08D57365E065E4D6D623B4367F45`, size 43,575,808 bytes. Previous installed executable backed up at `D:\Programs\_Backups\Stream-Tube_2026-11-29_voice-switch-fix_2026-11-29_22-34-12\streamtube.exe`. App launched successfully (PID 34876 at launch).

## 2026-11-30 — Markdown formatting cleanup
- Fixed malformed heading boundaries where Markdown headings were concatenated directly to preceding text/items in `TASKS.md`, `CURRENT_STATUS.md`, and `CHANGELOG.md`.
- Completed full repository scan of all Markdown files to confirm proper heading separation and zero remaining concatenated boundaries.

## 2026-11-30 — Mixer update scheduling / GPUI responsiveness

- Slider `Change` events now update the local preview/linked value only. The mpv `lavfi-complex` graph is applied on `Release`, avoiding repeated graph reinitialization while dragging.
- `apply_vot_mixer_settings()` now acquires `vot_graph_lock` only while validating ownership and enqueueing the graph command. It releases the lock before waiting for mpv's reply, so a pending 5-second command acknowledgement no longer holds the lock against cancellation.
- Cancellation and safe reload increment the mixer revision to invalidate queued stale updates. `begin_vot_safe_reload()` no longer acquires the graph lock on the GPUI thread. Cleanup ordering and existing job serialization remain in place.
- No `amix` EOF semantics or timestamp compensation were changed. No `aresample=async` was added. mpv graph replacement can still trigger `MPSEEK_EXACT`; the real A/V-sync root cause is not proven and this change is a responsiveness/race mitigation, not a confirmed sync fix.

### Validation — 2026-11-30

- Focused `vot_mixer_controller_tests`: PASS.
- Full serial suite: **174 passed, 0 failed, 38 ignored**.
- Pinned libmpv synthetic A/V fixture: PASS; 30 video samples, max absolute audio/video sync observed **33.3 ms**. This fixture does not exercise graph replacement or the real YouTube/Yandex path.
- Pinned libmpv local external-track mix/cleanup fixture: PASS.
- `cargo check --locked`: PASS.
- `cargo build --locked --release`: PASS.
- `git diff --check`: PASS.
- `rustfmt --edition 2024 --check src/player/controller.rs` still reports pre-existing formatting differences elsewhere in that file; no whole-file/global formatting was applied. The new block's reported formatting issue was corrected manually.
- Existing compiler warnings remain in unrelated code; no new warning was attributed to this change.

### Build artifacts / installation boundary

- Candidate: `target/release/streamtube.exe`, 43,576,320 bytes, SHA-256 `B89EFD8E38CDE10B3BE90AC82C884C6EB15303A80A2EB5016966E781F4ECE639`.
- Installed `D:\Programs\Stream Tube\streamtube.exe` was independently observed at 43,575,808 bytes, SHA-256 `58CADB127EBF70E3E15E4D0FB75EAF02E2E7A8EB2330360C29D6E94924D4A77B`, last-write 2026-11-30 17:04. Its provenance relative to the prior handoff is unverified.
- Candidate was NOT installed; the installed executable was not modified by this task.

### Remaining

- Real YouTube playback and audible VOT synchronization remain unverified. Do not send a new Yandex request or upload source audio for `XSVMmPcnjBQ` without explicit approval for that exact test video and conditional upload.
- Next: obtain that approval, then perform one controlled real-playback test and inspect the sanitized diagnostic log.

## 2026-12-01 — VOT failed-response translation_id handling fix
- Root cause investigated from `playback-diagnostics.log`: `lively_voice=true` requests were failing with `Возникла ошибка при переводе, попробуйте позже` or `VOT translation response omitted its translation ID`.
- Fixed `src/vot/provider.rs` so `status == 0` responses with an empty `translation_id` preserve Yandex's error message instead of bailing before `reply_from_translation`.
- Full serial suite PASS (175 passed, 0 failed, 38 ignored); release build PASS (`5419BB9A638137FED56D62CC9DE0022590F3C8E130F9260F35428B6CDFCBB314`, 43,578,880 bytes).
- Installed to `D:\Programs\Stream Tube\streamtube.exe` (previous binary backed up to `D:\Programs\_Backups\Stream-Tube_2026-12-01_provider-error-fix\streamtube.exe`); launch smoke test PASS (PID 51328).
- Remaining: real YouTube/Yandex playback verification by the user (including checking whether Live Voices is enabled in settings and whether Standard Voices succeeds).

## 2026-12-01 — Upstream v1.0.3 integration
- Merged official upstream `v1.0.3` (`b8d90756bdae746beab42f2589f218772f0f13b7`) into `integration/upstream-1.0.2` (merge commit `16863e4`).
- Backup branch: `backup/pre-1.0.3-2026-12-01` (`a73f434`).
- Preserved all Native VOT, Live Voices, Smart Mix, `vot_reload_retry`, and diagnostic instrumentation.
- Full serial test suite PASS: **185 passed, 0 failed, 39 ignored**.

## 2026-12-01 — Deep Technical Audit (Read-Only)
- Audited `src/vot/provider.rs`, `src/vot/audio.rs`, `src/vot/proto.rs`, `src/player/controller.rs`, and `src/player/mpv.rs` against `ilyhalight/voice-over-translation` and `FOSWLY/vot.js` at HEAD `1d0667b`.
- Confirmed `AUDIO_REQUESTED` is reachable via `translate_video_with_audio` (while `upload_audio_requested_video` is unused dead code).
- Identified Live Voices fallback narrowness, missing `used_lively_voice` UI propagation, and `mpv` `audio-add` bypassing app HTTP/proxy/IPv4 settings as primary gaps.

## 2026-12-01 — Corrective Source-Level Comparison (Read-Only)
- Verified `should_fallback_to_standard` (`"обычная озвучка"`) matches `translationHandler.ts:493` (`isLivelyVoiceUnavailableError`).
- Compared `YtDlpAudioStream` (`src/vot/audio.rs`) against `webAbr.ts` and `audioDownloader/index.ts`: chunking/lookahead/final-chunk metadata match; reference adds `completedAudioCache` for retries.
- `mpv` external track networking remains UNVERIFIED without a live same-URL comparison.

## 2026-12-02 — Controlled Standard Voices Live Run
- Controlled run with `vot_use_lively_voice = false` on `https://youtu.be/5zb2DTOSzDM` (PID 41520) reached `loadfile=queued` (`quality=2160 stream_kind=adaptive source=tv-account`) and did not reach `file_loaded` / `playback_restart` / `request_built` within 25s. Downstream VOT stages remain **UNVERIFIED** in this run.

## 2026-12-02 — 1080p Standard Voices End-to-End Verification
- Controlled 1080p run on `https://youtu.be/5zb2DTOSzDM` completed the full Standard Voices pipeline (`request_built` → `audio_ready` → `external_track_add=ready` → `mix_graph=active` → `pipeline=active`, `id=2 type=audio lang=ru external=true selected=true`).
- Confirms 2160p adaptive stream load latency was the reason the prior 25s run had not yet reached `FileLoaded`.

## 2026-12-02 — VOT Mode-Switching Failure Investigation (Read-Only)
- Confirmed why Standard Voices fails after switching back from a failed Live Voices attempt: `src/player/view.rs:2862` gates `start_vot_translation` on `if player.vot_status().is_some()`, which was cleared to `None` when Live Voices failed (`src/player/controller.rs:1985`).

## 2026-12-02 — VOT Mode-Switching Fix
- Fixed `vot-live-voices` toggle in `src/player/view.rs` via `Player::on_vot_voice_style_changed` (`src/player/controller.rs`): restarts/starts VOT whenever `playback_ready && video.is_some()`, even if `vot_status` was cleared to `None` by a prior failure.
- Full serial suite PASS; release build PASS. Interactive `Standard → Live → Standard` UI test still pending.

## 2026-12-02 — Live Voices Failure Root Cause (`status=7`)
- Confirmed on `https://youtu.be/5zb2DTOSzDM`: Yandex returns `http_status=200, status=7 (SESSION_REQUIRED), is_lively_voice=true, has_url=false, message=None` with empty `translation_id`. Live Voices requires an authenticated Yandex session.

## 2026-12-02 — Live Voices Authentication Requirements (Read-Only)
- Confirmed from `ilyhalight/voice-over-translation` (`src/stores/account.ts`, `src/modules/auth/window.ts`, `src/core/translationAuthError.ts`) that Live Voices uses an explicit Yandex OAuth `apiToken` (`votClient.provider.apiToken`), not browser cookies.
- Desktop integration should not scrape browser cookies; an explicit OAuth `apiToken` flow is required if Live Voices is to be supported.

## 2026-12-02 — Yandex OAuth Investigation & Desktop Design (Read-Only)
- Confirmed from `src/modules/auth/yandex.ts` that reference VOT uses OAuth 2.0 Authorization Code + PKCE (`S256`) with no `client_secret`, `expires_in` tracking, and no refresh token.
- Prepared minimal Desktop architecture (loopback OAuth + Windows Credential Manager/DPAPI + `YandexVotClient::api_token` + `status=7` handling). No source code modified.

## 2026-12-02 — `@vot.js/core` `apiToken` Protocol Verified (Read-Only)
- Confirmed from `@vot.js/core` (`^3.2.5`) `yandex.ts`: `Authorization: OAuth <apiToken>` is sent on `/video-translation/translate` (creation and polling) only when `useLivelyVoice` is `true`.

## 2026-12-02 — Final OAuth Implementation Specification (Read-Only)
- Confirmed `https://oauth.yandex.ru/verification_code` is incompatible with `127.0.0.1` loopback; safest minimal Windows flow is system-browser PKCE (`S256`) + user-pasted verification code (or manual token) + Windows Credential Manager/DPAPI storage + `Authorization: OAuth <token>` on Live Voices `/video-translation/translate` requests only.

## 2026-12-02 — Yandex OAuth MVP Implemented
- Implemented `src/vot/oauth.rs` (PKCE `S256`, `verification_code` / URL parser with `state` validation, token exchange, Windows DPAPI storage) and wired `Authorization: OAuth <token>` header isolation in `src/vot/provider.rs`.
- `vot::` tests PASS (37 passed, 0 failed, 5 ignored); release build PASS. Settings UI wiring and live OAuth verification remain pending.

## 2026-12-02 — Yandex OAuth Settings UI & `status=7` Lifecycle
- Wired Yandex Live Voices OAuth UI in `src/ui/pages/settings.rs` (`Section::Player`) and `status=7` expired-token clearing in `src/vot/provider.rs`.
- `vot::` tests PASS; release build PASS. Live Voices E2E with a real Yandex account remains unverified.

## 2026-12-02 — Final Static Audit of Yandex OAuth
- Static audit passed: DPAPI isolation, no secret logging, Standard Voices header isolation, error handling (corrupt DPAPI, expired token, failed exchange, `status=7`), and neutral `"Signed in to Yandex"` status label.
- `vot::` tests PASS; release build PASS. Real-account Live Voices E2E remains unverified.

## 2026-12-02 — Yandex OAuth / Live Voices E2E Test Checklist Ready
- Release binary: `D:\Develop\Stream-Tube-Desktop-integration\target\release\streamtube.exe` (43,670,528 bytes, `2026-12-02 13:17:43`, SHA-256 `6040EE947B7522FB99833AAC874FCAA51A5AF5DF16F9119BE9C6FF787888FBD9`).
- Real-account Live Voices E2E remains unverified until executed on the installed binary.
