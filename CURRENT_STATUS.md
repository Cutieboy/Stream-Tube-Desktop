# Current Status — Stream Tube Native VOT

## Актуальный checkpoint — 2026-11-29 (upstream 1.0.2 + Native VOT mixer)

- Текущая интеграционная рабочая копия: `D:\Develop\Stream-Tube-Desktop-integration`, ветка `integration/upstream-1.0.2`. Основа — опубликованная ветка форка `feature/native-vot` на `2724297f0b362a5a0796dfea9d40a2a3d2136f72`; upstream `main` — `59fad98695499f17f79081d7250c6b6a15431f63`.
- Upstream v1.0.2 интегрируется в форк; конфликтующие изменения `controller.rs` и `view.rs` разрешены на уровне отдельных hunks, не заменой файлов целиком. В общих ключах локалей приоритет у свежих upstream-переводов; VOT-only ключи сохранены. README сохраняет русскоязычную идентичность форка.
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
- No OAuth/Lively Voice path, worker or media-proxy routing is used.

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
- Keep worker/media-proxy and OAuth/Lively Voice out of this direct-provider path.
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