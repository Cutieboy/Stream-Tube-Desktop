# Tasks — Native VOT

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
