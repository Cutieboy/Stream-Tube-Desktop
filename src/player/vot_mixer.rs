use serde::{Deserialize, Serialize};

/// Persistent configuration for the native voice-over mix.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct VotMixerSettings {
    /// Base level of the original audio track (0.0–1.0).
    pub original_volume: f64,
    /// Base level of the Russian voice-over before optional boost (0.0–1.0).
    pub translation_volume: f64,
    /// Enables either Smart Ducking or fixed original-audio reduction.
    pub auto_reduce_original: bool,
    /// Uses the translated track as an RMS sidechain for the original audio.
    pub smart_ducking: bool,
    /// Original-audio level used when automatic reduction is on without Smart Ducking.
    pub fixed_reduced_volume: f64,
    /// Sidechain compression mix/strength (0.0–1.0).
    pub ducking_strength: f64,
    /// Applies the same percentage-point delta to the paired volume control.
    pub link_volumes: bool,
    /// Allows translation gain above 100%.
    pub audio_booster: bool,
    /// Translation multiplier when Audio Booster is enabled (1.0–4.0).
    pub audio_boost: f64,
}

impl Default for VotMixerSettings {
    fn default() -> Self {
        Self {
            original_volume: 1.0,
            translation_volume: 1.0,
            auto_reduce_original: true,
            smart_ducking: true,
            fixed_reduced_volume: 0.15,
            ducking_strength: 0.8,
            link_volumes: false,
            audio_booster: false,
            audio_boost: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TranslationMixConfig {
    pub original_gain: f64,
    pub translated_gain: f64,
    pub ducking_strength: Option<f64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MixerVolumeSource {
    Original,
    Translation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VotMixerPreset {
    SmartMix,
    FixedReduce,
    Balanced,
    TranslationOnly,
}

impl VotMixerSettings {
    /// Replaces non-finite values with defaults and clamps all gains to supported ranges.
    pub fn normalize(&mut self) {
        self.original_volume = normalize_gain(self.original_volume, 1.0, 0.0, 1.0);
        self.translation_volume = normalize_gain(self.translation_volume, 1.0, 0.0, 1.0);
        self.fixed_reduced_volume = normalize_gain(self.fixed_reduced_volume, 0.15, 0.0, 1.0);
        self.ducking_strength = normalize_gain(self.ducking_strength, 0.8, 0.0, 1.0);
        self.audio_boost = normalize_gain(self.audio_boost, 1.0, 1.0, 4.0);
    }

    /// Replaces all mixer options with the selected preset.
    pub fn apply_preset(&mut self, preset: VotMixerPreset) {
        let mut settings = Self::default();
        match preset {
            VotMixerPreset::SmartMix => {}
            VotMixerPreset::FixedReduce => {
                settings.auto_reduce_original = true;
                settings.smart_ducking = false;
                settings.fixed_reduced_volume = 0.15;
            }
            VotMixerPreset::Balanced => {
                settings.original_volume = 0.5;
                settings.auto_reduce_original = false;
                settings.smart_ducking = false;
            }
            VotMixerPreset::TranslationOnly => {
                settings.original_volume = 0.0;
                settings.auto_reduce_original = false;
                settings.smart_ducking = false;
            }
        }
        *self = settings;
    }

    /// Returns a preset only when every setting exactly matches its canonical values.
    pub fn active_preset(&self) -> Option<VotMixerPreset> {
        let mut current = *self;
        current.normalize();

        [
            VotMixerPreset::SmartMix,
            VotMixerPreset::FixedReduce,
            VotMixerPreset::Balanced,
            VotMixerPreset::TranslationOnly,
        ]
        .into_iter()
        .find(|preset| {
            let mut expected = Self::default();
            expected.apply_preset(*preset);
            current == expected
        })
    }

    /// Converts the user-facing settings into normalized gains for the mpv filter graph.
    pub fn graph_config(&self) -> TranslationMixConfig {
        let mut settings = *self;
        settings.normalize();

        let (original_gain, ducking_strength) = if !settings.auto_reduce_original {
            (settings.original_volume, None)
        } else if settings.smart_ducking {
            (settings.original_volume, Some(settings.ducking_strength))
        } else {
            (settings.fixed_reduced_volume, None)
        };

        let boost = if settings.audio_booster {
            settings.audio_boost
        } else {
            1.0
        };

        TranslationMixConfig {
            original_gain,
            translated_gain: settings.translation_volume * boost,
            ducking_strength,
        }
    }

    /// Sets one volume in percent and, when linking is enabled, applies the same
    /// percentage-point delta to the other volume. Both values are clamped to 0–100%.
    pub fn set_linked_volume(&mut self, source: MixerVolumeSource, next_percent: f64) {
        self.normalize();

        let current = match source {
            MixerVolumeSource::Original => self.original_volume,
            MixerVolumeSource::Translation => self.translation_volume,
        };
        let next = if next_percent.is_finite() {
            (next_percent / 100.0).clamp(0.0, 1.0)
        } else {
            current
        };
        let delta = next - current;

        match source {
            MixerVolumeSource::Original => {
                self.original_volume = next;
                if self.link_volumes {
                    self.translation_volume = (self.translation_volume + delta).clamp(0.0, 1.0);
                }
            }
            MixerVolumeSource::Translation => {
                self.translation_volume = next;
                if self.link_volumes {
                    self.original_volume = (self.original_volume + delta).clamp(0.0, 1.0);
                }
            }
        }
    }
}

fn normalize_gain(value: f64, fallback: f64, min: f64, max: f64) -> f64 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

#[cfg(test)]
mod tests {
    use super::{MixerVolumeSource, TranslationMixConfig, VotMixerPreset, VotMixerSettings};

    fn assert_close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn smart_mix_defaults_and_graph_mapping() {
        let settings = VotMixerSettings::default();

        assert_close(settings.original_volume, 1.0);
        assert_close(settings.translation_volume, 1.0);
        assert!(settings.auto_reduce_original);
        assert!(settings.smart_ducking);
        assert_close(settings.fixed_reduced_volume, 0.15);
        assert_close(settings.ducking_strength, 0.8);
        assert!(!settings.link_volumes);
        assert!(!settings.audio_booster);
        assert_close(settings.audio_boost, 1.0);
        assert_eq!(settings.active_preset(), Some(VotMixerPreset::SmartMix));
        assert_eq!(
            settings.graph_config(),
            TranslationMixConfig {
                original_gain: 1.0,
                translated_gain: 1.0,
                ducking_strength: Some(0.8),
            }
        );
    }

    #[test]
    fn all_presets_map_to_the_expected_settings() {
        let cases = [
            (
                VotMixerPreset::SmartMix,
                1.0,
                1.0,
                true,
                true,
                1.0,
                1.0,
                Some(0.8),
            ),
            (
                VotMixerPreset::FixedReduce,
                1.0,
                1.0,
                true,
                false,
                0.15,
                1.0,
                None,
            ),
            (
                VotMixerPreset::Balanced,
                0.5,
                1.0,
                false,
                false,
                0.5,
                1.0,
                None,
            ),
            (
                VotMixerPreset::TranslationOnly,
                0.0,
                1.0,
                false,
                false,
                0.0,
                1.0,
                None,
            ),
        ];

        for (
            preset,
            original,
            translation,
            auto,
            smart,
            expected_original_gain,
            expected_translation_gain,
            ducking,
        ) in cases
        {
            let mut settings = VotMixerSettings::default();
            settings.apply_preset(preset);

            assert_eq!(settings.active_preset(), Some(preset));
            assert_close(settings.original_volume, original);
            assert_close(settings.translation_volume, translation);
            assert_eq!(settings.auto_reduce_original, auto);
            assert_eq!(settings.smart_ducking, smart);
            assert!(!settings.link_volumes);
            assert!(!settings.audio_booster);
            assert_close(settings.audio_boost, 1.0);
            assert_eq!(
                settings.graph_config(),
                TranslationMixConfig {
                    original_gain: expected_original_gain,
                    translated_gain: expected_translation_gain,
                    ducking_strength: ducking,
                }
            );
        }
    }

    #[test]
    fn normalization_clamps_all_mixer_ranges() {
        let mut settings = VotMixerSettings {
            original_volume: -0.5,
            translation_volume: 1.5,
            fixed_reduced_volume: f64::NAN,
            ducking_strength: f64::INFINITY,
            audio_boost: 9.0,
            ..VotMixerSettings::default()
        };

        settings.normalize();

        assert_close(settings.original_volume, 0.0);
        assert_close(settings.translation_volume, 1.0);
        assert_close(settings.fixed_reduced_volume, 0.15);
        assert_close(settings.ducking_strength, 0.8);
        assert_close(settings.audio_boost, 4.0);
        assert_eq!(settings.active_preset(), None);
    }

    #[test]
    fn linked_volume_delta_is_symmetric_and_clamped() {
        let mut settings = VotMixerSettings {
            original_volume: 0.4,
            translation_volume: 0.6,
            link_volumes: true,
            ..VotMixerSettings::default()
        };

        settings.set_linked_volume(MixerVolumeSource::Original, 50.0);
        assert_close(settings.original_volume, 0.5);
        assert_close(settings.translation_volume, 0.7);

        settings.set_linked_volume(MixerVolumeSource::Translation, 60.0);
        assert_close(settings.original_volume, 0.4);
        assert_close(settings.translation_volume, 0.6);

        settings.original_volume = 0.98;
        settings.translation_volume = 0.98;
        settings.set_linked_volume(MixerVolumeSource::Original, 100.0);
        assert_close(settings.original_volume, 1.0);
        assert_close(settings.translation_volume, 1.0);

        settings.set_linked_volume(MixerVolumeSource::Translation, 0.0);
        assert_close(settings.original_volume, 0.0);
        assert_close(settings.translation_volume, 0.0);
    }

    #[test]
    fn translation_boost_never_exceeds_four() {
        let mut settings = VotMixerSettings {
            translation_volume: 1.0,
            audio_booster: true,
            audio_boost: 4.0,
            ..VotMixerSettings::default()
        };

        assert_close(settings.graph_config().translated_gain, 4.0);

        settings.translation_volume = 5.0;
        settings.audio_boost = 20.0;
        settings.normalize();

        assert_close(settings.graph_config().translated_gain, 4.0);
        assert!(settings.graph_config().translated_gain <= 4.0);
    }

    #[test]
    fn unlinked_volume_changes_do_not_move_the_other_track() {
        let mut settings = VotMixerSettings {
            original_volume: 0.4,
            translation_volume: 0.6,
            link_volumes: false,
            ..VotMixerSettings::default()
        };

        settings.set_linked_volume(MixerVolumeSource::Original, 75.0);

        assert_close(settings.original_volume, 0.75);
        assert_close(settings.translation_volume, 0.6);
    }
}