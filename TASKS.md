# Tasks — Native VOT

## Milestone A — Server-Side `/video-translation/cache` Codec (Preflight Deferred) — 2027-01-01

- [x] Verify `/video-translation/cache` protobuf schema against `FOSWLY/vot.js` (`packages/shared/src/protos/yandex.proto`).
- [x] Implement `CacheRequest`, `CacheItem`, `CacheResponse`, and decoders in `src/vot/proto.rs` with unit tests.
- [x] Remove unconditional `check_translation_cache()` call from `translate_video_with_audio_with_sleeper`; keep helper and OAuth-isolation tests under `#[cfg(test)]`.
- [ ] Re-enable production preflight only when its result is actually consumed (no latency/upload reduction claimed).
- [ ] Review Milestone A before starting Milestones B or C.

## Upstream v1.2.5 Integration & Deployment — 2027-01-01

- [x] Integrate upstream `v1.2.5` (`7659f82c0049508d3b0b163b58c862e2bb99acc2`) into `integration/upstream-1.0.7`.
- [x] Resolve conflicts in `README.md`, 15 locale JSONs (1067 keys each), `src/player/controller.rs`, `src/player/view.rs`, and `src/store.rs`.
- [x] Pass `cargo check --locked --no-default-features`, `cargo test --locked --features native-vot -- --test-threads=1` (371 passed, 0 failed, 55 ignored), and `cargo build --release --locked --features native-vot`.
- [x] Deploy `streamtube.exe` over `D:\Programs\Stream Tube` (SHA-256 verified) and confirm launch.
- [ ] Real-account Yandex OAuth / Live Voices E2E verification (`L3YkPyaQCKc`).

## Native VOT Optimization — 2026-12-27

- [x] Reduce default Yandex VOT polling interval to 10s, cap adaptive delay at 15s, respect server `Retry-After` (1–60s), and bound transient HTTP `429`/`503` retries at 2.
- [x] Add 30-min in-memory translation cache with `(video_id, source_lang, target_lang, use_lively_voice)` key, URL expiry/accessibility validation, and per-key singleflight deduplication.
- [x] Investigate active YouTube audio stream reuse vs. Morphe (`dual-vot-patches`), measure `yt-dlp` latency and bitrate overhead on `L3YkPyaQCKc`, and document exact architectural blockers.
- [ ] Real-account Yandex OAuth / Live Voices E2E verification (`L3YkPyaQCKc`).

## Upstream v1.2.0 Integration — 2026-12-25

- [x] Merge upstream `v1.2.0` (`293562d6122cd546f651748ca5001fde9b291d4e`) into `integration/upstream-1.0.7`.
- [x] Resolve conflicts in `README.md`, `src/player/controller.rs`, `src/player/mpv.rs`, and `src/player/view.rs`.
- [x] Preserve `default = ["native-vot"]`, Native VOT, Smart Mix, Yandex OAuth/PKCE/DPAPI, locale parity (15 × 1038 keys), and both proxy 502 regression tests.
- [x] Pass `cargo check --locked --no-default-features`, `cargo test --locked --features native-vot -- --test-threads=1` (329 passed, 0 failed, 51 ignored), and `cargo build --locked --release --features native-vot`.
- [ ] Real-account Yandex OAuth / Live Voices E2E verification (`L3YkPyaQCKc`).
- [ ] Review/integrate post-`v1.2.0` `upstream/main` commits in a separate update.

## Upstream v1.0.7 + Yandex OAuth MVP + GitHub Migration — 2026-12-14

- [x] Apply `stash@{0}` (Yandex OAuth MVP) and commit on `integration/upstream-1.0.7`.
- [x] Merge upstream `v1.0.7` (`0d2435f680fdab078aab4e2c4e7e40e348a2b82d`) and resolve conflicts while preserving Native VOT, Smart Mix, and `vot_reload_retry`.
- [x] Fix post-merge compilation and locale key parity (`ar`, `es-419`, `pl`, `pt`, `vi` synced to 1009 keys).
- [x] Pass `cargo test --locked --features native-vot -- --test-threads=1` (300 passed, 0 failed, 50 ignored) and `cargo build --locked --release --features native-vot`.
- [x] Push `integration/upstream-1.0.7` to `origin` (`Cutieboy/Stream-Tube-Desktop`) and clean up local `target/` build cache.
- [ ] Real-account Yandex OAuth / Live Voices E2E verification.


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


## P0 — Baseline and source inventory

- [x] Clone fork and verify feature/native-vot branch/remotes.
- [x] Pin VOT extension, core and CLI source revisions.
- [x] Document protobuf session/translation/audio messages and HMAC header flow.
- [x] Document worker trust boundary and endpoint hostname discrepancy.
- [x] Run offline FFmpeg synthetic mix/ducking graph test.
- [x] Run read-only HEAD probes without sending media or API payloads.

## P1 — Offline Rust protocol/provider

- [x] Add provider-independent request, chunk, reply and job-state model.
- [x] Add protobuf encoder/decoder for session, translation and audio messages.
- [x] Add HMAC-SHA256 RFC 4231 vector and Vtrans signature-header tests.
- [x] Add Yandex session create/cache and translation/audio protobuf client over injected transport.
- [x] Map FAILED / FINISHED / WAITING / LONG_WAITING / PART_CONTENT / AUDIO_REQUESTED / SESSION_REQUIRED statuses.
- [x] Add mock end-to-end AUDIO_REQUESTED -> audio PUT -> re-request -> FINISHED test.
- [x] Validate active translation ID and YouTube HTTPS source URLs.
- [x] Pin the public upstream HMAC constant as protocol configuration; allow `STREAMTUBE_VOT_CLIENT_KEY` override for rotation; no user OAuth credential required.
- [x] Make `native-vot` part of Cargo default features per user request; `--no-default-features` remains available.

## P2 — Audio acquisition and upload

- [x] Reuse app yt-dlp path, proxy and IPv4 preference.
- [x] Implement bounded stdout-to-chunk producer with one-chunk lookahead.
- [x] Drain stderr independently with bounded tail; avoid logging raw stderr.
- [x] Cancel/terminate yt-dlp process tree; validate empty/error streams.
- [x] Verify VOT chunk size, chunk index, file ID, version and final audioPartsLength against pinned CLI source.
- [x] Retry chunk upload serially (3 attempts, 1.5-second cancellation-aware delay).
- [x] Notify the job state machine only after a chunk upload succeeds.
- [x] Run real yt-dlp extraction through spawn_from_app_settings(): 1 chunk / 112,596 bytes, local only, no upload.
- [x] User explicitly authorized automatic source-audio upload when Yandex returns `AUDIO_REQUESTED`.

## P3 — libmpv integration

- [x] Add generic track-list Node parsing and observation; copy borrowed C event data into owned Rust track values.
- [x] Handle mpv command-reply events with unique high-bit reply userdata; fail pending waiters on shutdown.
- [x] Add HTTPS-validated translated-audio audio-add, wait for its command reply and newly discovered track ID; add audio-remove by ID.
- [x] Build lavfi-complex graph for original + translation mixing, optional sidechain ducking and gain validation; add graph reset and track cleanup helper.
- [x] Obtain the exact libmpv build pinned by the repository Windows workflow, verify archive SHA-256, and install DLL in ignored third_party/mpv.
- [x] Run manual Windows libmpv runtime test: local WAV track-list, audio-add, sidechain lavfi-complex activation and cleanup; ao=null, no network.
- [x] Verify low-volume playback through the real Windows WASAPI path using a generated local WAV (mpv volume 5; speaker/master-volume level not independently measured).
- [x] Verify pause, exact seek, speed change, resume, stop and reload through real libmpv/WASAPI using a local WAV.
- [x] Generate a synthetic local MP4 (640x360/30 fps + AAC), decode both streams with pinned libmpv and verify 30 avsync samples; max absolute offset 33.3 ms at playback time 1.033 s (muted WASAPI; mute=yes, volume=0).
- [ ] Verify rendered video + WASAPI synchronization on the actual desktop path, buffering under network stalls, cancellation during active playback and long-duration stability.

## P4 — Provider use, privacy and UI

- [x] Implement direct Yandex protocol adapter and bounded translation polling in offline/mock-tested code.
- [x] Keep worker/media-proxy route out of the initial adapter.
- [x] User requested always-on automatic Russian voice-over; no per-video confirmation. Cargo default features now include `native-vot`.
- [x] Add automatic playback-ready trigger: skip detected Russian; send non-Russian URL; if `AUDIO_REQUESTED`, upload source audio automatically; load/mix returned audio.
- [x] Add player-menu status row and cancellation while active; run provider work on GPUI's blocking executor with cancellation on video change/stop.
- [x] Serialize VOT jobs and share active translated-track ownership so stale cancellation cleanup cannot clear a newer mix graph.
- [ ] Add dedicated gain/progress controls if requested; target language is fixed to Russian and mixing uses fixed gains with sidechain ducking.
- [x] Exclude Lively Voice/OAuth path from the initial implementation.
- [x] User explicitly approved automatic URL submission and conditional source-audio upload for non-Russian videos; live test URL `L3YkPyaQCKc` completed.

## P5 — Delivery

- [x] Targeted VOT formatting, default and opt-in feature checks, VOT tests, UI compilation and manual downloader smoke test passed.
- [x] MPV adapter tests: 13 passed; all four manual real-engine runtime tests passed separately (ao=null lifecycle, muted WASAPI, low-volume WASAPI lifecycle, synthetic A/V + avsync).
- [x] Fix URL origin normalization; add regression test and verify live Yandex session-create through `AppHttpTransport` with random UUID only (no media).
- [x] Full repository cargo test --locked after automatic-mode changes: 118 passed, 0 failed, 33 ignored (2026-11-27).
- [x] `cargo build --locked` completed successfully with `native-vot` in default features; final default EXE verified: 46,243,328 bytes, SHA-256 `A7E4CCB5306369A82F0F45F70DA2D8123036956EA0AE59E86405B6F647447830`.
- [x] git diff --check passed.
- [x] Update handoff/status/changelog/integration notes/global project index for automatic Russian mode, live Yandex/mpv validation, job ownership and protocol configuration.
- [ ] Ask before committing, pushing or creating a PR.

## P4 — Real audio output

- [x] Add an ignored-by-default muted WASAPI runtime smoke test using local generated WAV; verify PlaybackRestart and advancing time-pos.
- [x] Rerun the existing ao=null runtime test after adding WASAPI coverage.
- [x] Run a low-volume (mpv volume 5) WASAPI playback test using generated local WAV; physical speaker/master-volume level not independently measured.
- [x] Verify pause/exact seek/speed/resume/reload/stop using real libmpv/WASAPI and local WAV.
- [x] Verify synthetic A/V decode and avsync telemetry with local MP4 on muted WASAPI (30 samples, max absolute offset 33.3 ms at 1.033 s; mute=yes, volume=0).
- [ ] Verify rendered video + WASAPI sync on the actual desktop output path.


## Latest verified checkpoint — 2026-11-27 12:46 +03

- [x] Verify Yandex signed session-create through the app's real HTTP transport using random UUID + module identifier only; do not send video URL/audio in this smoke test.
- [x] Verify feature EXE on disk: 46,207,488 bytes; SHA-256 `4309B3E910AD79EB4AB69329C0A30502E5417FD5F5EB381E37E7B4E3D233F9B3`.
- [x] Recheck branch/remotes/worktree and `git diff --check`; keep all changes uncommitted.
- [ ] Obtain explicit approval for one exact test video and the possibility of source-audio upload before any live translation request.
- [ ] Verify live translation request, `AUDIO_REQUESTED` upload, polling, final audio URL and playback.
- [ ] Add persistent opt-in and dedicated target-language/gain/progress controls.
- [ ] Verify desktop-rendered video + WASAPI sync, network stalls, cancellation and long-duration drift.


## Historical checkpoint — 2026-11-27 13:38 +03 (superseded by automatic-mode authorization below)

- [x] Reconfirm current branch, HEAD and remotes without changing Git state.
- [x] Reconfirm default and opt-in feature compilation with `cargo check --locked` and `cargo check --locked --features native-vot`.
- [x] Re-run exact live signed session-create regression through `AppHttpTransport`; PASS 1/1. Only random UUID + module identifier; no video URL or media.
- [x] Re-run mock `AUDIO_REQUESTED → audio PUT → poll → FINISHED` pipeline test; PASS 1/1 using `MockTransport` and synthetic fixture bytes; no network/media transfer.
- [x] `git diff --check` PASS.
- [ ] Obtain explicit chat approval for one exact test video and possible source-audio upload before translation creation.
- [ ] After approval only: send one translation request; inspect response status. If `AUDIO_REQUESTED`, upload bounded source-audio chunks only within the approved scope; poll to terminal state and inspect returned audio URL hostname without logging query tokens.
- [ ] Validate translated audio loading/mix and then cancellation/video replacement/resource cleanup under the approved test conditions.
- [x] Run current default and `native-vot` full regression suites (each 117 passed, 0 failed, 33 ignored) and `cargo build --locked --features native-vot` (exit 0; Cargo reported the existing EXE up to date, hash unchanged).

**No real translation request or source-audio upload has been performed.** The in-app confirmation remains required at runtime but does not replace the separate chat-level approval above.


## Current automatic-mode state — 2026-11-27 14:31 +03

- [x] User approved automatic URL submission and conditional source-audio upload for non-Russian videos; no per-video confirmation.
- [x] Automatic playback-ready trigger, Russian-language skip, yt-dlp metadata fallback, target `ru`, per-video deduplication, cancellation and track cleanup implemented.
- [x] Live Yandex translation for `L3YkPyaQCKc` completed (ID `500722718`, 30.23 s, audio host `vtrans.s3-private.mds.yandex.net`).
- [x] Live returned Yandex audio URL loaded as external track in pinned libmpv, mix graph activated and then cleaned with generated local WAV original: PASS.
- [x] Default Cargo feature includes `native-vot`; `cargo check --locked`, `cargo check --locked --no-default-features`, full default tests (118 passed / 0 failed / 33 ignored) and `git diff --check` PASS.
- [x] Default EXE rebuilt: 46,243,328 bytes; SHA-256 `A7E4CCB5306369A82F0F45F70DA2D8123036956EA0AE59E86405B6F647447830`.
- [x] User confirmed automatic trigger and voice-over work in the actual GPUI app with a non-Russian video.
- [ ] Verify Russian control video is skipped and video-change cancellation remains clean.
- [ ] Commit/push/PR only with separate user approval.


## Latest audio restoration fix — 2026-11-27 15:06 +03

- [x] Diagnose why original audio was not restored when disabling VOT: mpv does not reliably restore the original selected `aid` after `lavfi-complex` reset and external-track removal.
- [x] Add translated audio with `audio-add auto` so it does not take selection away from the original track.
- [x] Save original mpv audio track ID and explicitly reselect it on VOT cancellation/disable; restore after failed mix setup as well.
- [x] Guard worker-side cancellation cleanup by shared track ownership to prevent a late duplicate cleanup from undoing the UI's restoration.
- [x] Extend pinned-libmpv runtime test to assert selected-track behavior before and after cleanup; explicit restore PASS.
- [x] `cargo check --locked`, full tests (118 passed / 0 failed / 33 ignored), `cargo build --locked`, and `git diff --check` PASS.
- [x] Rebuilt `target\debug\streamtube.exe`: 46,243,840 bytes; SHA-256 `6CCC8B6BF8491FB8BE434EDDEC6C4111BCF55C2D3A9FDDD5C6B9EAA639E3488A`.
- [ ] User verifies the rebuilt EXE restores audible original audio after disabling voice-over.

## 2026-11-27 22:22 +03 — Upstream 0.7.7 sync and retry menu

- [x] Update fork main by fast-forward to upstream main commit 6223dbcc (99 upstream commits). The upstream release tag is v0.7.7-alpha (141a1d6); main is newer and includes PR #265 startup DB repair safety.
- [x] Commit local Native VOT implementation and retry UI (5d521ec).
- [x] Merge upstream main without rebasing or rewriting history (e223b1a).
- [x] Preserve upstream remember_played / autoplay behavior in Player::play, shared api/http request behavior, upstream locale additions and all Native VOT paths.
- [x] Implement clickable Restart voice-over for ready playback when original language is known non-Russian; add key to all 10 locales.
- [x] Validate merged build: check PASS, 153 tests passed / 0 failed / 38 ignored (serial), no-default check PASS, build PASS, pinned libmpv audio cleanup test PASS, locale parity 10 × 891.
- [ ] Push feature/native-vot to the fork origin.
- [ ] User verifies cancel → restart on a known non-Russian video.
- [ ] Verify Russian video is skipped and video-change cancellation remains clean.
- [ ] Commit/push/PR to upstream only if separately requested.


## 2026-11-28 — Next work: v1.0.1 base decision + Native VOT mixer

- [x] User approved the mixer design: preset + advanced mixer, independent source/translation gains, Smart Ducking, fixed reduction, link volumes, optional boost.
- [x] Save design doc: `docs/superpowers/specs/2026-11-28-native-vot-audio-mixer-design.md`.
- [x] Draft five-task implementation plan: `docs/superpowers/plans/2026-11-28-native-vot-audio-mixer.md`.
- [ ] User reviews the plan and selects execution mode (recommend Native in this session; tasks depend on shared sequential interfaces).
- [ ] Decide/approve advancing local feature base from the unfinished v1.0.0 merge to upstream v1.0.1 (main `3018208`); recommended before modifying player UI, because v1.0.1 refactors `view.rs`, `controller.rs`, `mpv.rs`.
- [ ] After base decision and plan approval: implement tasks 1–5; no real Yandex requests/audio uploads; do not commit/push without separate approval.

## 2026-11-28 — Upstream v1.0.1 sync and Russian fork README

- [CONFIRMED] Local `feature/native-vot` now includes upstream v1.0.1. Merge commits: v1.0.0 `e1f4e58788654be99f7df09d145feba5d4885c29`, v1.0.1 `99a3c6c6a7f55e54f16822b5a2011d9e0fc4ba99`. The latter has parents v1.0.0 merge and upstream main `30182085588a60f6d9251c42491d7c6990a782ac`; no rebase/force push.
- [CONFIRMED] Validation on merged v1.0.1 + Native VOT: `cargo check --locked` PASS; MPV focused tests 13 passed / 4 ignored; VOT focused tests 29 passed / 5 ignored; full serial suite 152 passed / 0 failed / 38 ignored; `cargo check --locked --no-default-features` PASS; `cargo build --locked` PASS; `git diff --check` PASS.
- [CONFIRMED] EXE: `target\\debug\\streamtube.exe`, 48,991,744 bytes, timestamp 2026-11-28 09:53:01 local; SHA-256 `2967ED34FC612D259F44A27F6F2A2411C4B9B65A4EE7F74412BD9F29160516C6`.
- [CONFIRMED] Fork default branch `main` fast-forwarded to upstream v1.0.1 `3018208`. Feature branch published with Native VOT and v1.0.1 base; after README synchronization its head is `88cd781210ab764eb2f04fa6884b78a8f2d98594`. No writes to the original upstream repository; no PR.
- [CONFIRMED] Public README updated in both fork branches in Russian. It explains the fork is independent/unofficial, summarizes Native VOT differences, states that the mixer is planned/not implemented, and discloses Yandex video URL/metadata and conditional source-audio processing. Default main README blob SHA `e41ff03f4187719d9454c0e42d4c0c298738ee55`; feature README blob SHA `9cfb86d43385933ebf18b3c16a67150314a16cf0`.
- [PENDING MANUAL GITHUB SETTING] Repository short Description field is still in English: `Native YouTube client for Windows in Rust, with SponsorBlock, DeArrow and Return YouTube Dislike built in`. GitHub connector exposes repository metadata read but no update-repository-description action. Suggested Russian Description: `Русскоязычный форк Stream Tube для Windows и Linux: нативный клиент YouTube на Rust/GPUI с SponsorBlock, DeArrow и Return YouTube Dislike. В экспериментальной ветке — автоматическая русская AI-озвучка (Yandex Native VOT); микшер озвучки в разработке.`
- [CONFIRMED] Five project continuity docs and `docs/superpowers/` mixer spec/plan remain uncommitted in the local working tree. Preserve them; do not use broad Git staging. No mixer implementation has started.
- [NEXT] Manually edit repository About → Description using the proposed Russian text. Then continue approved Native VOT mixer plan on top of v1.0.1; plan path `docs/superpowers/plans/2026-11-28-native-vot-audio-mixer.md`.

## 2026-11-29 follow-up — Native VOT playback defects

- [x] Reproduce active VOT `loadfile replace` failure on pinned libmpv with local fixture.
- [x] Verify cleanup-first replacement succeeds on pinned libmpv.
- [x] Add acknowledged async cleanup before `load_current()` reload; guard continuation by video ID and load serial.
- [x] Make live mixer graph updates await mpv command reply off GPUI; ignore stale revision completions.
- [x] Verify Native VOT and no-default-features compile checks.
- [x] Verify focused controller/model/UI mixer tests and pinned libmpv lifecycle test.
- [x] Verify muted WASAPI Smart Mix graph starts and advances playback with local fixtures.
- [ ] Add persistent regression test for `load_current()`/VOT cleanup interleavings (current mpv replace test is a temporary diagnostic; remove verified).
- [ ] Reproduce and instrument user-reported all-track silence with actual YouTube source track mapping and output signal.
- [x] ~~Implement a Live Voices provider/auth path; current Native VOT deliberately exposes Yandex only.~~ *(Superseded: Live Voices implemented via Yandex protobuf `use_lively_voice` on 2026-11-29; real server response remains unverified).*
- [x] Full serial suite and release build; install only after explicit approval.


## 2026-11-29 validation checkpoint

- [x] Full serial test suite: 172 passed / 0 failed / 38 ignored.
- [x] Release build with Native VOT.
- [x] Verify release artifact size and SHA-256; installed EXE remains unchanged.
- [x] `git diff --check`; confirm temporary diagnostics removed.
- [x] Record whole-repository rustfmt check failure as pre-existing formatting debt; avoid unrelated mass formatting.
- [ ] Add persistent regression test for `load_current()`/VOT cleanup interleavings.
- [ ] Reproduce user-reported Smart Mix silence with real YouTube track mapping and audible/output-signal validation.
- [x] ~~Implement Live Voices provider/auth path.~~ *(Superseded: Live Voices integrated via Yandex `use_lively_voice` setting/protocol).*
- [ ] Obtain user approval before installing the new EXE.


## 2026-11-29 installation checkpoint

- [x] Install verified Native VOT release EXE after explicit user approval.
- [x] Preserve and hash-verify previous installed EXE backup.
- [x] Verify installed EXE SHA-256 matches release artifact.
- [x] Launch installed app and confirm process remains alive for 6 seconds.
- [ ] Validate real YouTube voice-over and audio mixer audibility on user playback.
- [ ] Verify quality-switch regression on real playback.
- [ ] Implement persistent controller interleaving regression coverage.
- [x] ~~Investigate Live Voices provider/auth support.~~ *(Superseded: Live Voices integrated into Yandex provider on 2026-11-29).*


## 2026-11-29 Live Voices / Smart Mix follow-up

- [x] Research upstream Standard Voices vs Live Voices implementation.
- [x] Add persistent Native VOT Live Voices request setting and mixer-menu toggle (default Standard).
- [x] Encode `use_lively_voice` in request and propagate server's `is_lively_voice` response flag.
- [x] Add restricted fallback to Standard only for explicit ordinary-voice availability response.
- [x] Add protocol/provider tests and verify all 10 locale files.
- [x] Reproduce active libmpv graph hot-swap using PCM output; synthetic output remains non-silent.
- [x] Reject obsolete asynchronous mixer revisions before applying their graph.
- [x] Add safe track/mute diagnostic snapshot after successful graph application.
- [ ] Verify Smart Mix on the real YouTube video using diagnostic snapshot; identify and fix the remaining silence.
- [ ] Verify Live Voices against a live Yandex translation response and confirm the actual voice path.
- [ ] Install the new release only after explicit user approval.

## 2026-11-29 — Safe playback/VOT diagnostics (second diagnostic build)

- User authorized standing permission for code changes, rebuilds and reinstallations.
- Added persistent safe diagnostic events to `%APPDATA%\StreamTube\diagnostics\playback-diagnostics.log` for language gate/fallback, VOT provider stages, external mpv track addition (sanitized failure category), graph activation, original track snapshot, audio-only/quality toggles, `vid` mode, loadfile result, FileLoaded and PlaybackRestart track snapshots.
- No signed URLs, tokens, cookies, audio payloads or media URLs are logged.
- First diagnostic log showed Yandex READY twice; one external track add failed, a later add succeeded and the mix graph reached active state. Later attempts failed to identify the original audio track. Actual audibility remains unverified.
- Validation: `cargo check --locked --features native-vot` PASS; serial tests **174 passed / 0 failed / 38 ignored**; `cargo check --locked --no-default-features` PASS; release build PASS; `git diff --check` PASS.
- Installed diagnostic EXE SHA-256 `14CC683FFBAB10B52536641978698F9C39F579AD585596EC704813AA96F360F8`, 43,630,592 bytes. Backup of prior binary: `D:\Programs\_Backups\Stream-Tube_2026-11-29_diag2-preinstall_2026-11-29_21-27-01\streamtube.exe`.
- Next: real user test on `XSVMmPcnjBQ`, including Audio only ON/OFF once; inspect appended persistent log before changing playback code.

## 2026-11-30 — Markdown formatting cleanup
- [x] Fix malformed heading boundaries where headings were concatenated to preceding list items in `TASKS.md`, `CURRENT_STATUS.md`, and `CHANGELOG.md`.
- [x] Complete whole-repository scan of Markdown files and confirm clean heading syntax.

## 2026-12-01 — VOT failed-response translation_id handling fix
- [x] Fix `src/vot/provider.rs` so `status == 0` responses with empty `translation_id` preserve the server message and fallback eligibility.
- [x] Add regression test `failed_response_without_translation_id_preserves_message`.
- [x] Run full serial test suite (175/0/38) and release build (`5419BB9A638137FED56D62CC9DE0022590F3C8E130F9260F35428B6CDFCBB314`).
- [x] Back up prior EXE, install fixed release EXE, and verify launch (PID 51328).
- [ ] Verify real YouTube/Yandex translation playback in the installed app.


## 2026-11-30 — Mixer scheduling / responsiveness follow-up

- [x] Apply mixer graph only on Slider Release; keep Change events preview-only.
- [x] Move graph-command acknowledgement wait outside `vot_graph_lock`; preserve revision and cancellation checks.
- [x] Invalidate pending mixer updates during cancellation and safe reload; remove the safe-reload graph-lock acquisition from the GPUI thread.
- [x] Focused VOT controller tests, full serial suite, pinned-libmpv synthetic A/V test, pinned-libmpv mix/cleanup test, cargo check, release build and `git diff --check` passed.
- [ ] Verify actual A/V synchronization and audible VOT during real YouTube playback; root cause is still unconfirmed.
- [ ] Obtain explicit user approval before a new Yandex request for exact video `XSVMmPcnjBQ` and possible conditional source-audio upload.
- [ ] Do not install candidate EXE until the real-playback result is reviewed and installation is explicitly approved.

## 2026-12-01 — Upstream v1.0.3 integration
- [x] Verify official `v1.0.3` tag (`b8d90756bdae746beab42f2589f218772f0f13b7`) and create backup branch `backup/pre-1.0.3-2026-12-01`.
- [x] Merge `v1.0.3` into `integration/upstream-1.0.2` (`16863e4`), resolving `README.md` and `src/player/controller.rs` conflicts while preserving all Native VOT and `vot_reload_retry` logic.
- [x] Run full serial test suite (**185 passed, 0 failed, 39 ignored**).
- [ ] Build release binary on `v1.0.3` baseline and investigate translated audio network error.

## 2026-12-01 — Deep Technical Audit (Read-Only)
- [x] Audit Native VOT lifecycle, `AUDIO_REQUESTED` reachability, `YtDlpAudioStream` vs. browser strategies, protobuf compatibility, Live Voices, and `mpv` playback.
- [ ] Await explicit approval to implement remediation plan (remove dead `upload_audio_requested_video`, widen/clarify Live Voices fallback & UI state, route or proxy `audio-add` / add structured stage diagnostics).

## 2026-12-01 — Corrective Source-Level Comparison (Read-Only)
- [x] Fetch and compare `webAbr.ts`, `audioDownloader/index.ts`, `audioDownloader/strategies/index.ts`, and `translationHandler.ts` against `src/vot/audio.rs`, `src/vot/provider.rs`, and `src/vot/proto.rs`.
- [x] Correct prior Live Voices fallback conclusion (`"обычная озвучка"` matches reference).

## 2026-12-02 — Controlled Standard Voices Live Run
- [x] Set `vot_use_lively_voice = false` and run controlled launch on `https://youtu.be/5zb2DTOSzDM` (PID 41520).
- [ ] Capture `request_built`, `provider_request`, `AUDIO_REQUESTED` (if any), `audio_ready`, and `mpv audio-add` once stream reaches `FileLoaded` / `PlaybackRestart`.

## 2026-12-02 — 1080p Standard Voices End-to-End Verification
- [x] Verify `src/player/mpv.rs` event handling (`EV_FILE_LOADED`, `EV_PLAYBACK_RESTART`, `EV_END_FILE`).
- [x] Run controlled 1080p test on `https://youtu.be/5zb2DTOSzDM`: full Standard Voices pipeline reached `pipeline=active` with `id=2 type=audio lang=ru external=true selected=true`.

## 2026-12-02 — VOT Mode-Switching Failure Investigation (Read-Only)
- [x] Trace `Standard → Live → Standard` in `src/player/view.rs` and `src/player/controller.rs`.
- [ ] Fix `src/player/view.rs:2862` so toggling `Voice style` starts/restarts translation when `vot_status().is_none()` (or when `playback_ready` / `can_restart_vot_translation()`), not only when `vot_status().is_some()`.

## 2026-12-02 — VOT Mode-Switching Fix
- [x] Add `Player::on_vot_voice_style_changed` in `src/player/controller.rs` and wire `vot-live-voices` in `src/player/view.rs`.
- [x] Run full serial test suite and release build (`cargo build --locked --release --features native-vot`).
- [ ] Verify `Standard → Live → Standard` interactively in the running application.

## 2026-12-02 — Live Voices Failure Root Cause (`status=7`)
- [x] Reproduce Live Voices request with diagnostic logging: confirmed `http_status=200, status=7 (SESSION_REQUIRED), is_lively_voice=true, message=None`.

## 2026-12-02 — Live Voices Authentication Requirements (Read-Only)
- [x] Inspect reference extension Yandex auth (`translationAuthError.ts`, `stores/account.ts`, `modules/auth/window.ts`).
- [ ] Decide whether to implement explicit Yandex OAuth `apiToken` support in `YandexVotClient` or keep Live Voices disabled/gated behind OAuth.

## 2026-12-02 — Yandex OAuth Investigation & Desktop Design (Read-Only)
- [x] Inspect `src/modules/auth/yandex.ts` for exact PKCE OAuth flow, token exchange, and expiration handling.
- [ ] Implement Desktop Yandex OAuth (PKCE + loopback/manual token, Windows Credential Manager/DPAPI storage, `YandexVotClient::api_token`, `status=7` UI prompt) if approved.

## 2026-12-02 — `@vot.js/core` `apiToken` Protocol Verified (Read-Only)
- [x] Verify `@vot.js/core` `^3.2.5` `apiTokenHeader` (`Authorization: OAuth <token>`) and `src/modules/auth/consts.ts` OAuth constants.

## 2026-12-02 — Final OAuth Implementation Specification (Read-Only)
- [x] Finalize Windows OAuth specification (`verification_code` PKCE + manual code/token entry, no loopback assumption).
- [ ] Implement OAuth UI, PKCE exchange, Windows Credential Manager/DPAPI storage, and `Authorization: OAuth <token>` injection on Live Voices requests (awaiting approval).

## 2026-12-02 — Yandex OAuth MVP Implemented
- [x] Implement `src/vot/oauth.rs` (PKCE `S256`, `parse_callback_input`, `exchange_code`, Windows DPAPI storage).
- [x] Wire `Authorization: OAuth <token>` header isolation and `status=7` handling in `src/vot/provider.rs`.
- [x] Run `vot::` tests (37/0/5) and release build (`cargo build --locked --release --features native-vot`).
- [ ] Wire Settings UI for Yandex OAuth sign-in / verification-code input and test live Live Voices with a real Yandex account.

## 2026-12-02 — Yandex OAuth Settings UI & `status=7` Lifecycle
- [x] Wire Yandex Live Voices OAuth UI in `src/ui/pages/settings.rs` (Sign in, verification code/URL input, Connect, Sign out).
- [x] Update `status=7` (`SESSION_REQUIRED`) in `src/vot/provider.rs` to clear expired DPAPI token and never trigger Standard Voices fallback.
- [x] Run `vot::` tests and release build (`cargo build --locked --release --features native-vot`).
- [ ] Verify Live Voices end-to-end with a real Yandex account.

## 2026-12-02 — Final Static Audit of Yandex OAuth
- [x] Update status label to `"Signed in to Yandex"`, verify UI refresh, secret isolation, Standard Voices isolation, and error handling.
- [x] Re-run `vot::` tests and release build (`cargo build --locked --release --features native-vot`).

## 2026-12-02 — Yandex OAuth / Live Voices E2E Checklist
- [ ] Back up `D:\Programs\Stream Tube\streamtube.exe` and install `target\release\streamtube.exe` (`SHA-256: 6040EE947B7522FB99833AAC874FCAA51A5AF5DF16F9119BE9C6FF787888FBD9`).
- [ ] Test Standard Voices without OAuth (`pipeline=active`, no `Authorization` header).
- [ ] Test Yandex OAuth sign-in (`Settings -> Player -> Yandex Live Voices`), verify `vot_oauth.dpapi` created and persists across app restart.
- [ ] Test Live Voices (`requested_live=true`, `actual_live=true` or `status=7` handling) and Sign out (`vot_oauth.dpapi` removed).
