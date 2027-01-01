# Native VOT Audio Mixer — Design

**Date:** 2026-11-28  
**Status:** Approved by user on 2026-11-28  
**Project base:** Stream Tube 1.0.0 + existing `feature/native-vot`

## Intent

Make the original audio and Russian voice-over a first-class two-track mix. The viewer should be able to choose a quick listening mode, then open an advanced mixer for independent track levels and adaptive ducking, without restarting or requesting the translation again.

## Approaches considered

1. **Two independent sliders only.** Simple and predictable, but it omits the useful presets and adaptive/fixed reduction controls from the supplied Tampermonkey script.
2. **One balance slider.** Very compact, but it cannot set arbitrary independent track levels or boost translation independently.
3. **Presets + advanced mixer (selected).** Quick modes for normal viewing, with the complete controls available on demand. This follows the chosen UI direction and preserves the source script's distinct controls.

## Proposed user experience

Add **Voice-over mixer** below the existing Native VOT action in the player menu. It opens a dedicated, scrollable mixer view.

Quick presets:

- **Smart Mix (default):** original 100%, Russian 100%, automatic reduction on, Smart Ducking on at 80%.
- **Fixed Reduce:** original reduced to 15%, Russian 100%, automatic reduction on, Smart Ducking off.
- **Balanced:** original 50%, Russian 100%, automatic reduction off.
- **Translation Only:** original 0%, Russian 100%, automatic reduction off.

The advanced section exposes:

- **Original volume:** independent 0–100% gain.
- **Russian voice-over volume:** independent 0–100%; up to 400% when Audio Booster is enabled.
- **Automatically reduce original volume:** master switch for ducking/reduction.
- **Smart Ducking:** when on, the original is dynamically attenuated by the translated voice; when off but automatic reduction remains on, use the fixed reduced-volume level (default 15%).
- **Ducking strength:** 0–100%, default 80%.
- **Link volumes:** optional same-percentage-delta coupling of the two sliders, default off.
- **Audio Booster:** optional translation gain above 100%, default off.

Changing a preset updates its underlying settings. Any manual edit switches the displayed preset label to **Custom**. The normal player master-volume control remains the master output control; the mixer does not duplicate it.

## Audio implementation

Reuse the existing single libmpv `lavfi-complex` graph and the current external translated track. Do not introduce a second audio player.

Today the controller uses fixed gains (original 0.22, translated 1.0) and a fixed FFmpeg `sidechaincompress` configuration. Replace those constants with validated persistent settings and reapply the graph to the already-loaded track IDs when a mixer control is changed. This must not create a new Yandex request, re-download audio, or interrupt video playback. Apply updates through the non-blocking mpv command path; persist settings without doing disk writes for every pointer-move event.

**Smart Ducking implementation choice:** use FFmpeg's native sidechain compressor with RMS detection, driven by the Russian track, rather than adding a separate WebAudio/Rust analyser loop. Expose the ducking strength and tune threshold/attack/release against the supplied script's intent. The source script uses separate RMS open/close thresholds and a 520 ms hold; FFmpeg sidechain compression has its own threshold and envelope release, so the audible behavior should be equivalent in purpose (duck during translated speech, recover in pauses) but is not a line-for-line port of that timing algorithm. Validate the result with synthetic speech/silence fixtures and the pinned Windows libmpv build.

## Persistence and compatibility

Add `vot_*` fields to the existing `Settings` structure. It already uses Serde defaults, so existing user settings files must continue loading without migration or loss. Clamp all persisted gains and strengths before graph construction. Respect the current graph gain ceiling of 4.0 (400%).

## Non-goals

- No change to automatic language detection, Russian-language skip, Yandex protocol, or translation lifecycle.
- No extra confirmation or network request when changing audio settings.
- No second audio engine/player.
- No weakening of existing cancellation, track cleanup, or explicit restoration of the original mpv audio track.
- No commit, push, PR, or upstream write as part of implementation unless separately requested.

## Acceptance and verification

1. Original and Russian audio play simultaneously with independent levels.
2. Presets and advanced controls update the existing mix without re-translating.
3. Smart Ducking attenuates the original during translated speech and releases it in pauses; disabling it restores the un-ducked configured original level.
4. Fixed reduction, link-volume behavior, and Audio Booster respect their configured limits.
5. Settings persist across app restarts and older settings files still load.
6. Cancel/video change clears the mix, removes the external track, and restores the original audio selection.
7. Unit tests cover gain/strength clamping, preset mapping, and filter-graph generation; pinned-libmpv tests cover graph reconfiguration and cleanup; then run the full Rust test suite and build.
8. Real UI listening test confirms perceived levels, ducking/release behavior, and absence of clicks/gaps.

## Implementation assumptions to confirm

- Smart Mix defaults to original 100%, translation 100%, Smart Ducking enabled at 80% (during speech the compressor will reduce the original dynamically).
- Audio Booster exposes up to 400% translation gain, matching the existing mpv gain validator.
- Smart Ducking uses the native RMS sidechain filter and will be tuned for comparable behavior, not an exact reproduction of the userscript's WebAudio gate/hold timing.


## References

- User-supplied Tampermonkey source: `Вставленный текст(20261127-201639).txt` (separate original/translation sliders, linked-volume option, automatic reduction, Smart Ducking, fixed 15% reduction, 80% ducking strength, optional Audio Booster).
- FFmpeg filter reference: https://ffmpeg.org/ffmpeg-filters.html#sidechaincompress (RMS detection, threshold, ratio, attack, release and mix controls).