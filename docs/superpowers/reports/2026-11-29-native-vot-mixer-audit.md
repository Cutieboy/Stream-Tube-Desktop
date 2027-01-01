# Native VOT mixer — read-only audit

**Date:** 2026-11-29  
**Branch:** `feature/native-vot`  
**Scope:** Read-only review of `controller.rs`, `view.rs`, `mpv.rs`, `vot_mixer.rs`, store integration, locale/test evidence and Git diff. No source files were modified during the audit.

## Confirmed completed checks

- UI helper tests: `player::view::vot_mixer_view_tests` — 2 passed, 0 failed. Evidence: local `target/mixer-task4-ui-tests.log`.
- Locale parity: user-verified 10 JSON files, 908 keys each, 17 mixer keys present, zero missing/extra keys.
- Controller helper tests and graph tests were previously reported passing; they do not establish correctness of every asynchronous interleaving.
- `git diff --check` passed locally.
- No tests or builds were rerun during this audit.

## Findings

### P1 — linked volume controls do not synchronize the companion SliderState

File: `src/player/view.rs`

- Original slider handler: lines 203–215.
- Translation slider handler: lines 218–233.
- SliderState synchronization occurs on mixer-menu open (2617–2649) and preset selection (2818–2849), not on linked-volume changes.

The settings model updates both gains and the graph receives the new values, but the other slider's UI thumb is not updated during a drag. Its displayed value can therefore disagree with its thumb. The implementation plan explicitly requires companion-slider synchronization without event feedback.

### P2 — failed VOT job may leave a transient mixer preview

File: `src/player/controller.rs`

- Preview/persistence logic: lines 1277–1282.
- Error completion branch: lines 1653–1658.

The error branch clears VOT job state but does not explicitly clear `vot_mixer_preview`. If a job fails while a slider Change preview is still pending, preview values may remain effective. This edge case is not established by current tests; add an explicit reset and regression test.

## Async-controller assessment

The code contains graph/job mutexes, cancellation checks, video-ID and cancellation-token checks in the callback, and translated-track ownership checks around cleanup. `Mpv::command` uses `mpv_command_async`, so the suspected synchronous mpv command call on the GPUI thread is not supported by the implementation.

Still required: deterministic tests for cancellation/restart/video-replacement interleavings, plus a pinned-libmpv test that replaces the graph repeatedly while preserving the same two track IDs and then restores the original audio track.

## Remaining validation

1. Fix linked SliderState synchronization and add tests for both slider directions.
2. Clear transient preview on all terminal failure paths and test it.
3. Exercise real graph replacement with pinned Windows libmpv while retaining track IDs.
4. Run synthetic original/voice bursts separated by silence; measure ducking and recovery at multiple strengths.
5. Run full regression/check/build and verify the resulting EXE.
6. Perform a real listening check; do not claim perceptual tuning based on unit tests alone.

## Formatting scope

The local diff includes broad rustfmt-style rewrites in pre-existing sections of `controller.rs`, `mpv.rs` and `view.rs` (imports, wrapped expressions/signatures, struct literals, and unrelated player/render logic). This is not all mixer functionality. Keep this churn under review; do not blindly revert it because the same files also contain required upstream and mixer changes.

## Publication

- Published source and project docs on `feature/native-vot`.
- Published head at audit time: `7b56188eac04176604db1239a9386dfbad039ca8`.
- Two fast-forward commits were used; the second restores full contents of the four files exceeding the file reader's 1000-line default.
- No PR opened; `main` and `upstream` were not modified.
- Generated `target/` outputs, logs, binaries and local runtime assets were not uploaded.
