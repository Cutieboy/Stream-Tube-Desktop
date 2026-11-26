# Native VOT Integration — implementation notes

Status: investigation / architecture gate (2026-11-26)
Branch: `feature/native-vot`
Upstream request: [Stream Tube issue #64](https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop/issues/64)

## Repository baseline

- Fork: `Cutieboy/Stream-Tube-Desktop`; public fork of `Avaneesh-Inamdar/Stream-Tube-Desktop`.
- The fork's `main` and upstream `main` were at the same commit when checked: `bdcab2590e96a15add4bcb8df794f0dc65f88d9b`.
- Stream Tube is Rust 2024 + GPUI and embeds libmpv through a dynamic FFI wrapper (`src/player/mpv.rs`).
- Playback state, stream loading and audio volume/track selection live primarily in `src/player/controller.rs`.
- Settings UI is in `src/ui/pages/settings.rs`; persistent settings are in `src/store.rs`.
- Current player has a single libmpv playback graph and an audio-track selector. No second audio source / mixer abstraction was found in the inspected files.

## VOT project facts

The upstream VOT README describes a browser userscript/extension and lists:
- separate original and translated volume controls;
- adaptive ducking of original audio while translation is speaking;
- translated speech and subtitle support;
- Yandex translation/browser technology;
- optional proxy services for translation and media.
The README explicitly warns that its listed VOT worker proxy does not work in Russia. VOT's LICENSE is MIT.

## Contributor constraints

Stream Tube's CONTRIBUTING.md says changes that send telemetry/analytics or other data to a new destination will not be merged. Any VOT backend must therefore be opt-in and clearly disclose what media/audio/text is sent and to whom. No VOT proxy endpoint should be hard-coded as a default.

## Architecture decision (provisional)

Do not embed the browser extension or execute its userscript in the desktop app. The maintainable direction is a native Rust integration with a provider boundary:

1. A provider trait accepts a media/audio source and returns a translated audio stream plus timed captions (or an explicit unsupported/error result).
2. Provider configuration is disabled by default. Enabling a remote provider requires explicit consent and a visible endpoint/provider setting.
3. Playback integration must preserve original audio and allow independent original/translation gain plus ducking.
4. Translation must not block the main GPUI thread; cancellation, timeout, retry and playback seek/restart behavior must be specified.
5. Subtitle rendering should reuse Stream Tube's existing caption pipeline where possible.
6. Provider-specific API/authentication must live behind the provider module, not in UI or playback controller code.

## Critical feasibility gate

The inspected VOT README does not establish a stable, documented public API contract for direct native use. Before implementing a provider, inspect `vot.js` and `vot-cli` source and determine:
- whether they expose a reusable API or only browser/CLI orchestration;
- how source media is obtained and segmented;
- whether translation requires uploading audio, source URLs, or subtitles;
- what Yandex endpoints and credentials are required;
- whether direct Yandex access works from the intended regions without the VOT proxy;
- how translated audio timing and chunk boundaries are represented.

Do not claim VOT compatibility until this contract is verified.

## Planned implementation sequence

- [ ] Inspect VOT `vot.js`, `vot-cli`, worker/backend and media-proxy code; document API and data flow.
- [ ] Prototype provider independently of GPUI and libmpv; test a short public sample.
- [ ] Add provider/configuration types and persistence, disabled by default.
- [ ] Add asynchronous translation lifecycle with cancellation and bounded buffering.
- [ ] Add second audio source/mixing and independent gain/ducking without regressing existing mpv controls.
- [ ] Add settings UI, consent disclosure, status/errors and language selection.
- [ ] Add unit/integration tests and Windows/Linux CI validation.
- [ ] Build and run on Windows; inspect CPU/RAM and playback synchronization.
- [ ] Submit a focused PR to upstream issue #64 only after real end-to-end verification.

## Current limitations

The GitHub connector can inspect and commit text changes, but the authorized Mechrevo desktop MCP session is currently terminated. The local Windows build/test cycle therefore has not run. Do not report a working implementation until local source checkout, build and playback tests are available.
