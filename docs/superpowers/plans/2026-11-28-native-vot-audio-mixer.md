# Native VOT Audio Mixer Implementation Plan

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


> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add quick voice-over presets and a persistent advanced mixer for independent original/Russian gains, Smart Ducking, fixed reduction, linked volumes and optional translation boost.

**Architecture:** Keep one libmpv `lavfi-complex` graph and the existing external Russian track. A small pure mixer-settings module owns presets, validation and graph parameters; the player controller applies changed parameters to active track IDs without another translation request. GPUI sliders preview changes live and persist on release.

**Tech Stack:** Rust, Serde, GPUI / gpui-kit SliderState, libmpv, FFmpeg `sidechaincompress`, embedded JSON locale catalogues.

**Spec:** `docs/superpowers/specs/2026-11-28-native-vot-audio-mixer-design.md`

## Global Constraints

- Reuse the existing libmpv instance, external Russian track and `lavfi-complex`; no second audio player.
- Preserve automatic language detection, Yandex translation flow, cancellation, video-change cleanup and explicit original-track restoration.
- Mixer changes must not restart translation, fetch another audio URL or interrupt playback.
- Defaults: original 100%, translation 100%, auto-reduction on, Smart Ducking on, strength 80%, fixed reduced level 15%, volume linking off, Audio Booster off.
- Original/translation base gains: 0–100%; optional boost: 1×–4×; final translation graph gain must not exceed 4.0.
- Smart Ducking uses RMS sidechain compression driven by translated audio: threshold 0.012, ratio 20, attack 110 ms, release 600 ms; ducking strength maps to the filter's `mix` parameter. This approximates the userscript's audible behavior; it does not reproduce its separate RMS gate and 520 ms hold exactly.
- Work on `feature/native-vot` in the Cutieboy fork. Commit and fast-forward push to the fork when validated; never push or create commits in upstream.
- Integration baseline: fork head `2724297f0b362a5a0796dfea9d40a2a3d2136f72` plus upstream `main` v1.0.2 `59fad98695499f17f79081d7250c6b6a15431f63`; merged and pushed as `6456eccf97f1a053348a55f13a319fcee6b5a6a4`. Preserve the isolated original workspace and avoid destructive Git operations.

## Review Focus

1. **Legacy/malformed settings:** older JSON must load with defaults; all gains/strengths must be normalized. Tests: `store::tests::legacy_settings_load_with_default_vot_mixer`, `player::vot_mixer::tests::normalization_clamps_all_mixer_ranges`.
2. **Audio Booster boundary:** base volume × boost never exceeds 4.0. Test: `player::vot_mixer::tests::translation_boost_never_exceeds_four`.
3. **Linked slider boundary:** same-delta behavior is symmetric and clamps at 0/100 without feedback loops. Test: `player::vot_mixer::tests::linked_volume_delta_is_symmetric_and_clamped`.
4. **VOT absent/pending:** settings persist for next translation; graph update is sent only after both track IDs are owned. Controller test covers absent, pending and active cases.
5. **Cancel/video replacement race:** a late slider/worker update must not reinstall a graph after cancellation or on another video; original `aid` restoration remains authoritative. Extend cancellation and pinned-libmpv tests.

---

### Task 1: Mixer model, presets and persistent settings

**Files:** Create `src/player/vot_mixer.rs`; modify `src/player/mod.rs`, `src/store.rs`; tests in the new module and store tests.

**Interfaces:**
- `VotMixerSettings` derives `Clone, Copy, Debug, Serialize, Deserialize, PartialEq` and contains:
  - `original_volume: f64` (0.0–1.0, default 1.0)
  - `translation_volume: f64` (0.0–1.0, default 1.0)
  - `auto_reduce_original: bool` (default true)
  - `smart_ducking: bool` (default true)
  - `fixed_reduced_volume: f64` (0.0–1.0, default 0.15)
  - `ducking_strength: f64` (0.0–1.0, default 0.8)
  - `link_volumes: bool` (default false)
  - `audio_booster: bool` (default false)
  - `audio_boost: f64` (1.0–4.0, default 1.0)
- `MixerVolumeSource::{Original, Translation}`; `VotMixerPreset::{SmartMix, FixedReduce, Balanced, TranslationOnly}`.
- `TranslationMixConfig { original_gain: f64, translated_gain: f64, ducking_strength: Option<f64> }`.
- `VotMixerSettings::normalize(&mut self)`, `apply_preset(&mut self, preset: VotMixerPreset)`, `active_preset(&self) -> Option<VotMixerPreset>`, `graph_config(&self) -> TranslationMixConfig`, and `set_linked_volume(&mut self, source: MixerVolumeSource, next_percent: f64)`.
- Graph mapping: if auto-reduction is off, original gain = `original_volume`; if auto-reduction is on and Smart Ducking is off, original gain = `fixed_reduced_volume`; if both are on, original gain = `original_volume` and `ducking_strength=Some(strength)`. Translation gain = `translation_volume * (audio_booster ? audio_boost : 1.0)`.
- Add `pub vot_mixer: VotMixerSettings` to `store::Settings`; absent field in existing JSON must deserialize to defaults.

- [ ] **Step 1: Write failing tests** for Smart Mix defaults (100/100, auto+smart on, strength 80, fixed 15, link/booster off), all four presets, invalid ranges, symmetric linked-volume deltas/clamping and maximum final boost 4.0.
- [ ] **Step 2: Verify failure.** Run `cargo test --locked player::vot_mixer::tests -- --nocapture`; expected missing model/functions.
- [ ] **Step 3: Implement pure mixer settings/preset/graph-config functions** in `src/player/vot_mixer.rs`. Smart Mix = orig100/trans100/auto+smart/strength80; Fixed Reduce = fixed original15/trans100/auto/no-smart; Balanced = orig50/trans100/auto off; Translation Only = orig0/trans100/auto off.
- [ ] **Step 4: Add Serde-defaulted settings to `Settings` and call mixer normalization from `normalize_settings`.**
- [ ] **Step 5: Add legacy-JSON regression and rerun focused tests.** Run `cargo test --locked legacy_settings_load_with_default_vot_mixer -- --nocapture` and `cargo test --locked player::vot_mixer::tests -- --nocapture`; expected PASS.

### Task 2: Configurable libmpv graph and Smart Ducking

**Files:** Modify `src/player/mpv.rs`; consume `src/player/vot_mixer.rs`; tests in `src/player/mpv.rs`.

**Interfaces:**
- `build_translation_mix_graph(original_audio_id: i64, translated_audio_id: i64, config: &TranslationMixConfig) -> Result<String>`.
- `Mpv::set_translation_mix_graph(&self, original_audio_id: i64, translated_audio_id: i64, config: &TranslationMixConfig) -> Result<oneshot::Receiver<MpvCommandReply>>`.
- `Mpv::set_translation_mix_graph_blocking(&self, original_audio_id: i64, translated_audio_id: i64, config: &TranslationMixConfig, timeout: Duration) -> Result<()>`.
- `Mpv::apply_translation_mix_graph(&self, original_audio_id: i64, translated_audio_id: i64, config: &TranslationMixConfig) -> Result<()>` queues a fire-and-forget `set lavfi-complex` for slider interaction.

- [ ] **Step 1: Write failing graph tests** for smart mode (RMS, threshold 0.012, ratio 20, attack 110, release 600, mix=strength), fixed mode (no sidechain), independent gains and invalid track/gain/strength rejection.
- [ ] **Step 2: Verify failure.** Run `cargo test --locked player::mpv::tests:: -- --nocapture`.
- [ ] **Step 3: Implement config-driven graph generation.** Smart mode splits the translated track into audible voice + sidechain and compresses the original before `amix`; fixed mode supplies the fixed original gain without compressor; keep `normalize=0`.
- [ ] **Step 4: Add non-blocking graph replacement** through the existing mpv async command path; never block GPUI.
- [ ] **Step 5: Rerun graph tests; expected PASS.**

### Task 3: Controller live reconfiguration and ownership

**Files:** Modify `src/player/controller.rs`; consume mixer/MPV config; tests in controller and MPV modules.

**Interfaces:**
- Add transient `vot_mixer_preview: Option<VotMixerSettings>` to `Player`.
- Add `vot_mixer_settings(&self) -> VotMixerSettings` (preview if present, otherwise persisted).
- Add `apply_vot_mixer_settings(&mut self, settings: VotMixerSettings, persist: bool, cx: &mut Context<Self>)`; `persist=false` updates preview + active graph only; `persist=true` updates `store::Settings.vot_mixer`, clears preview and applies the final graph.
- Initial graph construction reads `store::settings_snapshot().vot_mixer` immediately before graph application, not before the asynchronous Yandex request completes.

- [ ] **Step 1: Write failing controller tests**: no active VOT = persist only/no mpv graph command; preview = in-memory only; release = one persistent update; active VOT with both owned track IDs = graph refresh.
- [ ] **Step 2: Verify failure.** Run `cargo test --locked player::controller::tests:: -- --nocapture`.
- [ ] **Step 3: Implement preview/persist behavior and gate graph updates** on the current owned original and translated track IDs. Never enqueue graph updates for cancelled/stale video jobs.
- [ ] **Step 4: Replace the hard-coded 0.22/1.0/true initial graph parameters** with config derived from current persistent mixer settings when the translated track is ready.
- [ ] **Step 5: Extend stale-worker/cancel tests** to prove a late update cannot reinstall a graph after cancellation; ensure cleanup still removes the translated track and explicitly restores original `aid`.
- [ ] **Step 6: Run focused controller tests and pinned-libmpv lifecycle test.** Run `cargo test --locked player::controller::tests:: -- --nocapture` and, when bundled libmpv is available, `cargo test --locked pinned_libmpv_loads_tracks_builds_mix_and_cleans_up -- --ignored --nocapture`; expected PASS.

### Task 4: GPUI player-menu mixer and localization

**Files:** Modify `src/player/view.rs`; all ten JSON catalogues in `src/i18n/locales/{az,de,fr,ja,kk,ru,tr,uk,zh-CN,zh-TW}.json`.

**Interfaces:**
- Add `Menu::VoiceOverMixer` and a localized `Voice-over mixer` row below the Native VOT action; it configures both current and future voice-overs.
- Add a scrollable panel with presets Smart Mix, Fixed Reduce, Balanced, Translation Only and Custom state.
- Slider controls: Original volume (0–100%), Russian voice-over volume (0–100%), Fixed reduced volume (shown when auto-reduction is on and Smart Ducking is off), Ducking strength (shown when both are on), and Boost amount (100–400%, shown only while Audio Booster is on).
- Switches: Automatically reduce original volume, Smart Ducking, Link volumes and Audio Booster. Smart Ducking is disabled while automatic reduction is off.
- Use `gpui_kit::component::slider::{Slider, SliderState, SliderEvent}`; keep slider entities/subscriptions in `PlayerView`. Change `render_menu` to accept `&mut Window` so slider state can be synchronized from current mixer settings.
- `SliderEvent::Change` previews via `Player::apply_vot_mixer_settings(..., false, ...)`; `SliderEvent::Release` persists via `(..., true, ...)`. Preset/toggle clicks persist once. Linked-volume changes update the paired slider without an event-feedback loop.
- Localize these exact source strings across all ten catalogues: `Voice-over mixer`, `Smart Mix`, `Fixed Reduce`, `Balanced`, `Translation Only`, `Custom`, `Original volume`, `Russian voice-over`, `Automatically reduce original volume`, `Smart Ducking`, `Fixed reduced volume`, `Ducking strength`, `Link volumes`, `Audio Booster`, `Boost amount`, `Applies to this and future voice-overs`, `Settings will apply to the next voice-over`.

- [ ] **Step 1: Write tests for preset label/state mappers** and applicability of fixed-reduction/Smart-Ducking/booster controls.
- [ ] **Step 2: Add slider entities and subscriptions.** Synchronize linked companion values without event recursion; do not write settings on every pointer-move.
- [ ] **Step 3: Add the submenu and controls.** Preserve the current VOT cancel/restart action and 1.0.0 menu ordering; show whether settings apply live or on the next voice-over.
- [ ] **Step 4: Add all new UI strings to all ten locale catalogues**; English remains the source-string fallback.
- [ ] **Step 5: Run UI/helper tests and validate JSON/key parity** across all ten locales; expected valid JSON and identical source-key sets.

### Task 5: Runtime, regression, build and handoff

**Files:** Update existing `AI_AGENT_HANDOFF.md`, `CURRENT_STATUS.md`, `TASKS.md`, `CHANGELOG.md`, `docs/vot/INTEGRATION_NOTES.md`.

- [x] **Step 1: Validate Smart Ducking on a synthetic local fixture**. At 80% strength, original RMS dropped 8.14 dB during translation bursts and returned to baseline in silence; no network or user media.
- [x] **Step 2: Verify pinned Windows libmpv graph/track lifecycle**. `pinned_libmpv_loads_tracks_builds_mix_and_cleans_up` passed against the pinned DLL; cancellation and original-track restoration are covered by the runtime test.
- [x] **Step 3: Run full validation:** serial `cargo test --locked -- --quiet --test-threads=1` PASS (172/0/38); `cargo check --locked --no-default-features` PASS; release build PASS; `git diff --check` PASS. Global rustfmt remains noisy due pre-existing formatting drift; no repository-wide formatting was applied.
- [x] **Step 4: Verify the resulting EXE**; path, size, timestamp and SHA-256 are recorded in `CURRENT_STATUS.md`. Isolated GUI smoke test PASS. Installed app was not overwritten.
- [x] **Step 5: Update and read back canonical continuity docs.** Test evidence, merge state and remaining listening/install actions are recorded. Commit and push were made only to the authorized Cutieboy fork.

## Execution Notes

- Execute tasks serially: settings model, graph signature, controller API and GPUI subscriptions share interfaces.
- A real listening check remains necessary after synthetic/libmpv verification; do not claim perceptual tuning is complete based on compilation alone.
- Do not issue a new real Yandex translation request or upload source audio during mixer implementation; use existing/pinned test tracks or local fixtures.