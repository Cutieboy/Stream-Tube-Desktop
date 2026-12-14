# VOT Protocol and Playback Research

Date: 2026-11-26
Project: Stream Tube native VOT
Status: source-level analysis + offline filter test; no live translation request

## Source snapshots (pinned locally)

| Repository | Branch | Commit |
|---|---|---|
| ilyhalight/voice-over-translation | master | `b2210b7cad3f536447b3bea8ea6cc0cd9aa0ac5b` |
| FOSWLY/vot.js | main | `990c9c1f632558a471f534cba3a633ee54ff9647` |
| FOSWLY/vot-cli | main | `4844193e812d1fb04927d95b9069c2ede2eb5f6b` |

VOT JS core package version: 3.2.5. Its current shared config reports:
- Yandex API: `api.browser.yandex.ru`
- Worker: `vot-worker.toil.cc`
- Media proxy: `media-proxy.toil.cc`
- component version: `26.11.1.1124`
- minimum audio chunk size: 5,295,308 bytes

Do not copy the embedded HMAC key into documentation or logs.

## Confirmed protocol shape

### 1. Session

- POST `/session/create` with protobuf `YandexSessionRequest { uuid, module }`.
- For video translation, module is `video-translation`.
- Response protobuf returns `secretKey` and `expires`.
- The client caches the session until expiry.

### 2. Translation request

POST `/video-translation/translate` with protobuf `VideoTranslationRequest`.

The inspected encoder sets the following fields:
- `url` (YouTube source URL)
- `firstRequest`
- `duration`
- `unknown0=true`, `unknown1=false`, `unknown2=true`
- source `language` and `responseLanguage`
- `forceSourceLang`
- optional `translationHelp`
- `wasStream`
- `configVersion=2`
- `bypassCache`
- `useLivelyVoice`
- `videoTitle`

The request is authenticated using HMAC-SHA256 signatures:
- one signature covers the protobuf body;
- another signature covers the session token string `uuid:path:componentVersion`;
- request headers carry the per-session secret key and signed token.

The HMAC client key is embedded in VOT's source config. It is not a user's Yandex password/token. The standard voice path does not add an OAuth token. An `Authorization: OAuth ...` header is only added when `useLivelyVoice` is enabled; do not enable that path in the initial integration.

### 3. Translation states

The provider handles:
- `FAILED`
- `FINISHED`
- `PART_CONTENT`
- `WAITING`
- `LONG_WAITING`
- `AUDIO_REQUESTED`

`PART_CONTENT` can return a partial audio URL and a remaining time; the client must poll again for the full translation. `WAITING` and `LONG_WAITING` require bounded polling with cancellation and backoff.

### 4. Original audio upload

Some new YouTube videos return `AUDIO_REQUESTED`. VOT's CLI downloads the best audio stream with yt-dlp and uploads chunks.

PUT `/video-translation/audio` with protobuf `VideoTranslationAudioRequest`:
- `translationId`
- source `url`
- either `audioInfo` for one file, or `partialAudioInfo` for chunks
- chunk metadata includes `chunkId`, `audioPartsLength`, `fileId`, `version`

The current shared config sets `minChunkSize=5,295,308` bytes. The CLI uses a streaming yt-dlp path and then polls translation status again. Do not use the extension's browser-only SABR/WEB_ABR/WEB_MSE_PROXY acquisition logic.

### 5. Worker trust boundary

`VOTNextWorkerProvider`:
- sends the raw protobuf body to the configured worker host;
- places the actual Yandex request headers into `X-VOT-Headers` as Base64-encoded JSON;
- sends a VOT JS User-Agent.

Those headers include the session secret and request signatures. Therefore the worker can see the signed session headers, source URL, protobuf request, and uploaded audio bytes. Its server-side forwarding/retention implementation was not verified from the checked client repositories.

The deprecated `VOTWorkerProvider` uses a different JSON envelope containing headers and an array of body bytes. Do not implement the deprecated envelope.

## Endpoint discrepancy and current network probe

There are several different worker hostnames in the checked VOT materials:
- current `vot.js` core config: `vot-worker.toil.cc`;
- VOT extension changelog: `vot.toil.cc` (described as a load balancer);
- extension README: `vot-new.toil-dump.workers.dev`, explicitly marked as not working in Russia.

These are not interchangeable. The native app must use an explicitly configurable endpoint and must not silently hard-code an old proxy hostname.

Read-only HEAD probes from the PC (no video URL, token, or media sent):
| Host | Result |
|---|---|
| `api.browser.yandex.ru` | TLS succeeded; root returned HTTP 404 |
| `media-proxy.toil.cc` | TLS succeeded; root returned HTTP 404 |
| `vot-worker.toil.cc` | TLS handshake failed (curl 35) |
| `vot.toil.cc` | TLS handshake failed (curl 35) |
| `vot-new.toil-dump.workers.dev` | HTTP 204 |

The DNS answers observed for these names were in synthetic-looking ranges `198.18.x.x` and `fc00::/…`; this is consistent with a local Fake-IP/TUN resolver, but the exact resolver mapping was not independently proven. Therefore these probes describe the current routed PC connection, not direct reachability from a Russian ISP. A root HEAD 404/204 is not an API compatibility test.

No `/session/create`, translation, or audio-upload request was sent. No media or source video URL was submitted.

## Stream Tube audio acquisition

- `src/api/streams.rs` invokes yt-dlp with `-J` to inventory formats; the result includes direct audio format URLs.
- `src/downloads.rs::ytdlp_run` already owns yt-dlp process creation, proxy settings, IPv4 preference, progress, cancellation, and iOS-client retry. It writes completed downloads to a file.
- VOT needs a bounded chunk producer. The best reuse path is a dedicated streaming helper based on the same configured yt-dlp binary and settings, with stdout piped as audio bytes, stderr drained independently, cancellation killing the child, and chunks bounded to VOT's required size. Avoid writing a second downloader or duplicating proxy/IPv4 logic.
- A temporary-file fallback is simpler but costs disk space and delays translation until the download completes. The CLI's streaming approach is preferable if it can be integrated safely.

## Stream Tube playback architecture

Official mpv manual:
- `audio-add <url> [flags [title [lang]]]` loads an external audio track.
- `audio-remove <id>` removes an external audio track.
- `lavfi-complex` can select multiple audio tracks by `aidN`, mix them to `[ao]`, and be changed at runtime.
- External files can be loaded alongside the video; a second mpv clock is not required.

Candidate single-instance graph (track IDs must be discovered dynamically):
```
[aidORIG]volume=0.25[orig];
[aidVOT]asplit=2[voice][side];
[orig][side]sidechaincompress=threshold=0.02:ratio=6:attack=20:release=250[ducked];
[ducked][voice]amix=inputs=2:normalize=0[ao]
```

The equivalent FFmpeg filter graph was run locally with two synthetic sine inputs and returned exit code 0 (`FILTER_GRAPH_TEST=PASS`). This validates the filter syntax in FFmpeg only; it does not validate the graph inside this PC's libmpv build.

Current Stream Tube wrapper findings:
- one libmpv instance owns video and audio;
- `Mpv::command` uses `mpv_command_async` with reply userdata 0;
- `Mpv::command_sync` uses blocking `mpv_command`;
- the event loop currently ignores command-reply events;
- `OBSERVED` does not include `track-list`;
- the Node parser currently extracts only the cache-state structure, not generic track-list entries;
- therefore the integration needs track-list parsing/observation and a non-blocking completion path for `audio-add`. Do not call a potentially network-blocking synchronous `audio-add` from the UI thread.
- The controller must clear the filter graph and remove the VOT track on stop, video change, cancellation, or failed load.

## Runtime limitations

- `mpv.exe` is not installed.
- `libmpv-2.dll` is absent from `third_party\mpv` and was not found under `D:\Develop` or `D:\Downloads`.
- Thus MPV runtime testing and real audio playback cannot yet be performed.
- Baseline `cargo check --locked` passed before these documentation-only changes.

## Next implementation sequence

1. Add pure Rust protocol model/state-machine tests with a mock provider; no network calls.
2. Implement and test protobuf encoding/decoding and HMAC generation against safe, locally generated fixtures. Never log the key or session headers.
3. Implement the streaming yt-dlp chunk producer with cancellation and bounded memory.
4. Extend the libmpv wrapper to observe/parse track-list and handle async command replies; then add/remove external audio and update `lavfi-complex`.
5. Build with the real Windows libmpv DLL and test synchronization, seek, pause, speed changes, buffering, and cleanup.
6. Only after explicit user approval, send a public test URL and its audio to the disclosed provider endpoint.

## References

- VOT core source: `_work\2026-11-26\vot.js`
- VOT CLI source: `_work\2026-11-26\vot-cli`
- VOT extension source/README: `_work\2026-11-26\voice-over-translation`
- mpv manual: https://mpv.io/manual/master/
- Stream Tube files: `src\api\streams.rs`, `src\downloads.rs`, `src\player\mpv.rs`, `src\player\controller.rs`


## Offline prototype progress

A test-only provider-independent state machine now exists in `src\vot.rs` (included from `main.rs` only under `cfg(test)`). It models provider replies, job lifecycle, chunk ordering, translation-ID consistency, and cancellation. A scripted mock provider verifies the normal waiting/audio-requested/upload/partial/ready flow. Five tests pass. This is scaffolding only; no provider HTTP client or application runtime behavior has been added.
