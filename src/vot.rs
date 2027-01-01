//! Provider-independent VOT job model.
//!
//! This module is test- or feature-gated. Constructing its types performs no I/O.
//! With `native-vot`, playback-ready videos whose detected original audio language
//! is not Russian are translated automatically; Yandex may request source-audio
//! chunks. Application startup itself never invokes VOT.

use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Starts one bounded Yandex VOT job. This synchronous entry point must run
/// on a blocking worker, never on the GPUI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslationAudio {
    pub audio_url: String,
    pub used_lively_voice: bool,
}

pub fn translate_video(
    request: &TranslationRequest,
    cancel: &AtomicBool,
) -> anyhow::Result<TranslationAudio> {
    cache::shared_cache().get_or_translate(request, cancel, |req, cancel| {
        let mut client = provider::YandexVotClient::from_environment()?;
        let translated = provider::translate_video_with_audio(&mut client, req, cancel, 120)?;
        Ok(TranslationAudio {
            audio_url: translated.audio_url,
            used_lively_voice: translated.used_lively_voice,
        })
    })
}

pub fn invalidate_cached_translation(request: &TranslationRequest) {
    cache::shared_cache().invalidate(request);
}

pub(crate) fn invalidate_live_voice_cache() {
    cache::shared_cache().invalidate_live_voices();
}

#[path = "vot/audio.rs"]
mod audio;
#[path = "vot/cache.rs"]
mod cache;
#[path = "vot/oauth.rs"]
pub mod oauth;
#[path = "vot/proto.rs"]
mod proto;
#[path = "vot/provider.rs"]
mod provider;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslationRequest {
    pub video_id: String,
    pub video_url: String,
    pub duration_secs: u64,
    pub source_language: Option<String>,
    pub target_language: String,
    pub use_lively_voice: bool,
    pub video_title: String,
}

/// Returns whether a detected source language needs a Russian voice-over.
/// `None` means the language is absent or an unknown placeholder and must not
/// be guessed; callers may perform a metadata fallback before deciding.
pub fn needs_russian_voice_over(source_language: Option<&str>) -> Option<bool> {
    let language = source_language?.trim();
    let base = language.split(['-', '_']).next()?.trim();
    if base.is_empty()
        || matches!(
            base.to_ascii_lowercase().as_str(),
            "und" | "zxx" | "mul" | "qaa" | "none" | "unknown"
        )
    {
        return None;
    }
    let base = base.to_ascii_lowercase();
    Some(!matches!(base.as_str(), "ru" | "rus" | "russian"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioChunk {
    /// Zero-based chunk index.
    pub index: usize,
    /// Unknown until the producer reaches EOF; only the final VOT chunk carries the count.
    pub total_chunks: Option<usize>,
    pub is_last: bool,
    /// Stable identifier shared by all chunks in one upload.
    pub file_id: String,
    pub bytes: Vec<u8>,
}

/// Provider response normalized away from any specific wire format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProviderReply {
    Waiting {
        translation_id: String,
        retry_after: Option<Duration>,
        remaining: Option<Duration>,
    },
    AudioRequested {
        translation_id: String,
    },
    Partial {
        translation_id: String,
        audio_url: String,
        retry_after: Option<Duration>,
        used_lively_voice: bool,
    },
    Ready {
        translation_id: String,
        audio_url: String,
        used_lively_voice: bool,
    },
    Failed {
        translation_id: Option<String>,
        message: String,
    },
}

/// The provider boundary is synchronous by design: callers must run it on a
/// background/blocking executor, never on the GPUI thread.
pub trait TranslationProvider {
    type Error;

    fn begin(&mut self, request: &TranslationRequest) -> Result<ProviderReply, Self::Error>;

    fn upload_audio_chunk(
        &mut self,
        video_url: &str,
        translation_id: &str,
        chunk: &AudioChunk,
    ) -> Result<(), Self::Error>;

    fn poll(&mut self, video_url: &str, translation_id: &str)
    -> Result<ProviderReply, Self::Error>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobState {
    Idle,
    Requesting,
    Waiting {
        translation_id: String,
        retry_after: Option<Duration>,
        remaining: Option<Duration>,
    },
    AudioRequested {
        translation_id: String,
    },
    UploadingAudio {
        translation_id: String,
        next_chunk: usize,
        total_chunks: Option<usize>,
    },
    Partial {
        translation_id: String,
        audio_url: String,
        retry_after: Option<Duration>,
        used_lively_voice: bool,
    },
    Ready {
        translation_id: String,
        audio_url: String,
        used_lively_voice: bool,
    },
    Failed {
        translation_id: Option<String>,
        message: String,
    },
    Cancelled,
}

impl JobState {
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Ready { .. } | Self::Failed { .. } | Self::Cancelled
        )
    }

    fn translation_id(&self) -> Option<&str> {
        match self {
            Self::Waiting { translation_id, .. }
            | Self::AudioRequested { translation_id }
            | Self::UploadingAudio { translation_id, .. }
            | Self::Partial { translation_id, .. }
            | Self::Ready { translation_id, .. } => Some(translation_id),
            Self::Failed { translation_id, .. } => translation_id.as_deref(),
            Self::Idle | Self::Requesting | Self::Cancelled => None,
        }
    }

    fn label(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Requesting => "requesting",
            Self::Waiting { .. } => "waiting",
            Self::AudioRequested { .. } => "audio_requested",
            Self::UploadingAudio { .. } => "uploading_audio",
            Self::Partial { .. } => "partial",
            Self::Ready { .. } => "ready",
            Self::Failed { .. } => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransitionError {
    AlreadyStarted,
    TerminalState,
    InvalidTransition {
        from: &'static str,
        to: &'static str,
    },
    TranslationIdChanged,
    ZeroChunks,
    NotAwaitingAudio,
    NotUploadingAudio,
    ChunkCountMismatch {
        expected: usize,
        actual: usize,
    },
    OutOfOrderChunk {
        expected: usize,
        actual: usize,
    },
    EmptyChunk,
    MissingFinalChunkCount,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslationJob {
    state: JobState,
}

impl Default for TranslationJob {
    fn default() -> Self {
        Self::new()
    }
}

impl TranslationJob {
    pub fn new() -> Self {
        Self {
            state: JobState::Idle,
        }
    }

    pub fn state(&self) -> &JobState {
        &self.state
    }

    pub fn start(&mut self) -> Result<(), TransitionError> {
        if self.state != JobState::Idle {
            return Err(TransitionError::AlreadyStarted);
        }
        self.state = JobState::Requesting;
        Ok(())
    }

    pub fn cancel(&mut self) {
        if !self.state.is_terminal() {
            self.state = JobState::Cancelled;
        }
    }

    pub fn apply_reply(&mut self, reply: ProviderReply) -> Result<(), TransitionError> {
        if self.state.is_terminal() {
            return Err(TransitionError::TerminalState);
        }

        let (next_id, next_state, allowed) = match reply {
            ProviderReply::Waiting {
                translation_id,
                retry_after,
                remaining,
            } => (
                Some(translation_id.clone()),
                JobState::Waiting {
                    translation_id,
                    retry_after,
                    remaining,
                },
                matches!(
                    self.state,
                    JobState::Requesting
                        | JobState::Waiting { .. }
                        | JobState::UploadingAudio { .. }
                        | JobState::Partial { .. }
                ),
            ),
            ProviderReply::AudioRequested { translation_id } => (
                Some(translation_id.clone()),
                JobState::AudioRequested { translation_id },
                matches!(
                    self.state,
                    JobState::Requesting
                        | JobState::Waiting { .. }
                        | JobState::AudioRequested { .. }
                ),
            ),
            ProviderReply::Partial {
                translation_id,
                audio_url,
                retry_after,
                used_lively_voice,
            } => (
                Some(translation_id.clone()),
                JobState::Partial {
                    translation_id,
                    audio_url,
                    retry_after,
                    used_lively_voice,
                },
                matches!(
                    self.state,
                    JobState::Requesting | JobState::Waiting { .. } | JobState::Partial { .. }
                ),
            ),
            ProviderReply::Ready {
                translation_id,
                audio_url,
                used_lively_voice,
            } => (
                Some(translation_id.clone()),
                JobState::Ready {
                    translation_id,
                    audio_url,
                    used_lively_voice,
                },
                matches!(
                    self.state,
                    JobState::Requesting | JobState::Waiting { .. } | JobState::Partial { .. }
                ),
            ),
            ProviderReply::Failed {
                translation_id,
                message,
            } => (
                translation_id,
                JobState::Failed {
                    translation_id: None,
                    message,
                },
                true,
            ),
        };

        if !allowed {
            return Err(TransitionError::InvalidTransition {
                from: self.state.label(),
                to: next_state.label(),
            });
        }

        if let (Some(current), Some(next)) = (self.state.translation_id(), next_id.as_deref()) {
            if current != next {
                return Err(TransitionError::TranslationIdChanged);
            }
        }

        self.state = match next_state {
            JobState::Failed { message, .. } => JobState::Failed {
                translation_id: next_id,
                message,
            },
            state => state,
        };
        Ok(())
    }

    pub fn begin_audio_upload(
        &mut self,
        total_chunks: Option<usize>,
    ) -> Result<(), TransitionError> {
        if total_chunks == Some(0) {
            return Err(TransitionError::ZeroChunks);
        }
        let JobState::AudioRequested { translation_id } = &self.state else {
            return Err(TransitionError::NotAwaitingAudio);
        };
        self.state = JobState::UploadingAudio {
            translation_id: translation_id.clone(),
            next_chunk: 0,
            total_chunks,
        };
        Ok(())
    }

    pub fn mark_audio_chunk_uploaded(&mut self, chunk: &AudioChunk) -> Result<(), TransitionError> {
        if chunk.bytes.is_empty() {
            return Err(TransitionError::EmptyChunk);
        }
        let JobState::UploadingAudio {
            translation_id,
            next_chunk,
            total_chunks,
        } = &self.state
        else {
            return Err(TransitionError::NotUploadingAudio);
        };

        if chunk.index != *next_chunk {
            return Err(TransitionError::OutOfOrderChunk {
                expected: *next_chunk,
                actual: chunk.index,
            });
        }
        if let Some(actual) = chunk.total_chunks {
            if let Some(expected) = *total_chunks {
                if actual != expected {
                    return Err(TransitionError::ChunkCountMismatch { expected, actual });
                }
            }
        }

        let next = next_chunk + 1;
        if !chunk.is_last && chunk.total_chunks.is_some() {
            return Err(TransitionError::InvalidTransition {
                from: "uploading_audio",
                to: "premature_total",
            });
        }
        let declared_total = chunk.total_chunks.or(*total_chunks);
        if chunk.is_last {
            let Some(total) = declared_total else {
                return Err(TransitionError::MissingFinalChunkCount);
            };
            if total != next {
                return Err(TransitionError::ChunkCountMismatch {
                    expected: next,
                    actual: total,
                });
            }
        }

        let translation_id = translation_id.clone();
        self.state = if chunk.is_last {
            // The provider's next poll determines whether it is still waiting,
            // has partial content, or has finished. Do not invent a retry delay.
            JobState::Waiting {
                translation_id,
                retry_after: None,
                remaining: None,
            }
        } else {
            JobState::UploadingAudio {
                translation_id,
                next_chunk: next,
                total_chunks: declared_total,
            }
        };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct MockProvider {
        replies: VecDeque<ProviderReply>,
        uploaded_chunks: Vec<(usize, Option<usize>)>,
    }

    impl MockProvider {
        fn with_replies(replies: impl IntoIterator<Item = ProviderReply>) -> Self {
            Self {
                replies: replies.into_iter().collect(),
                uploaded_chunks: Vec::new(),
            }
        }

        fn next_reply(&mut self) -> Result<ProviderReply, &'static str> {
            self.replies.pop_front().ok_or("no scripted reply")
        }
    }

    impl TranslationProvider for MockProvider {
        type Error = &'static str;

        fn begin(&mut self, _request: &TranslationRequest) -> Result<ProviderReply, Self::Error> {
            self.next_reply()
        }

        fn upload_audio_chunk(
            &mut self,
            _video_url: &str,
            _translation_id: &str,
            chunk: &AudioChunk,
        ) -> Result<(), Self::Error> {
            if chunk.bytes.is_empty() {
                return Err("empty chunk");
            }
            self.uploaded_chunks.push((chunk.index, chunk.total_chunks));
            Ok(())
        }

        fn poll(
            &mut self,
            _video_url: &str,
            _translation_id: &str,
        ) -> Result<ProviderReply, Self::Error> {
            self.next_reply()
        }
    }

    fn request() -> TranslationRequest {
        TranslationRequest {
            video_id: "test-video".into(),
            video_url: "https://www.youtube.com/watch?v=test-video".into(),
            duration_secs: 120,
            source_language: None,
            target_language: "ru".into(),
            use_lively_voice: false,
            video_title: "Offline fixture".into(),
        }
    }

    fn chunk(index: usize, total_chunks: usize) -> AudioChunk {
        AudioChunk {
            index,
            total_chunks: (index + 1 == total_chunks).then_some(total_chunks),
            is_last: index + 1 == total_chunks,
            file_id: "fixture-file-id".into(),
            bytes: vec![1, 2, 3],
        }
    }

    #[test]
    fn russian_voice_over_language_gate_is_conservative() {
        assert_eq!(super::needs_russian_voice_over(Some("ru")), Some(false));
        assert_eq!(super::needs_russian_voice_over(Some("ru-RU")), Some(false));
        assert_eq!(super::needs_russian_voice_over(Some("rus")), Some(false));
        assert_eq!(super::needs_russian_voice_over(Some("Russian")), Some(false));
        assert_eq!(super::needs_russian_voice_over(Some("en-US")), Some(true));
        assert_eq!(super::needs_russian_voice_over(Some("fr")), Some(true));
        assert_eq!(super::needs_russian_voice_over(Some("und")), None);
        assert_eq!(super::needs_russian_voice_over(None), None);
    }

    #[test]
    fn waiting_audio_upload_partial_then_ready() {
        let id = "translation-1".to_string();
        let mut provider = MockProvider::with_replies([
            ProviderReply::Waiting {
                translation_id: id.clone(),
                retry_after: Some(Duration::from_secs(5)),
                remaining: Some(Duration::from_secs(30)),
            },
            ProviderReply::AudioRequested {
                translation_id: id.clone(),
            },
            ProviderReply::Partial {
                translation_id: id.clone(),
                audio_url: "https://example.invalid/partial.mp3".into(),
                retry_after: Some(Duration::from_secs(10)),
                used_lively_voice: false,
            },
            ProviderReply::Ready {
                translation_id: id.clone(),
                audio_url: "https://example.invalid/final.mp3".into(),
                used_lively_voice: false,
            },
        ]);

        let req = request();
        let mut job = TranslationJob::new();
        job.start().unwrap();

        job.apply_reply(provider.begin(&req).unwrap()).unwrap();
        assert!(matches!(job.state(), JobState::Waiting { .. }));

        job.apply_reply(provider.poll(&req.video_url, &id).unwrap())
            .unwrap();
        job.begin_audio_upload(Some(2)).unwrap();

        for i in 0..2 {
            let part = chunk(i, 2);
            provider
                .upload_audio_chunk(&req.video_url, &id, &part)
                .unwrap();
            job.mark_audio_chunk_uploaded(&part).unwrap();
        }
        assert!(matches!(
            job.state(),
            JobState::Waiting {
                retry_after: None,
                ..
            }
        ));

        job.apply_reply(provider.poll(&req.video_url, &id).unwrap())
            .unwrap();
        assert!(matches!(job.state(), JobState::Partial { .. }));

        job.apply_reply(provider.poll(&req.video_url, &id).unwrap())
            .unwrap();
        assert!(
            matches!(job.state(), JobState::Ready { audio_url, .. } if audio_url.ends_with("final.mp3"))
        );
        assert!(job.state().is_terminal());
        assert_eq!(provider.uploaded_chunks, vec![(0, None), (1, Some(2))]);
    }

    #[test]
    fn rejects_out_of_order_audio_chunks() {
        let mut job = TranslationJob::new();
        job.start().unwrap();
        job.apply_reply(ProviderReply::AudioRequested {
            translation_id: "translation-1".into(),
        })
        .unwrap();
        job.begin_audio_upload(Some(2)).unwrap();

        assert_eq!(
            job.mark_audio_chunk_uploaded(&chunk(1, 2)),
            Err(TransitionError::OutOfOrderChunk {
                expected: 0,
                actual: 1,
            })
        );
    }

    #[test]
    fn streaming_audio_upload_allows_unknown_total_until_last_chunk() {
        let mut job = TranslationJob::new();
        job.start().unwrap();
        job.apply_reply(ProviderReply::AudioRequested {
            translation_id: "translation-stream".into(),
        })
        .unwrap();
        job.begin_audio_upload(None).unwrap();

        let first = AudioChunk {
            index: 0,
            total_chunks: None,
            is_last: false,
            file_id: "stream-file".into(),
            bytes: vec![1, 2, 3],
        };
        job.mark_audio_chunk_uploaded(&first).unwrap();
        assert!(matches!(
            job.state(),
            JobState::UploadingAudio {
                next_chunk: 1,
                total_chunks: None,
                ..
            }
        ));

        let last = AudioChunk {
            index: 1,
            total_chunks: Some(2),
            is_last: true,
            file_id: "stream-file".into(),
            bytes: vec![4, 5],
        };
        job.mark_audio_chunk_uploaded(&last).unwrap();
        assert!(matches!(job.state(), JobState::Waiting { .. }));
    }

    #[test]
    fn rejects_final_chunk_without_total_chunk_count() {
        let mut job = TranslationJob::new();
        job.start().unwrap();
        job.apply_reply(ProviderReply::AudioRequested {
            translation_id: "translation-1".into(),
        })
        .unwrap();
        job.begin_audio_upload(None).unwrap();
        let missing_total = AudioChunk {
            index: 0,
            total_chunks: None,
            is_last: true,
            file_id: "fixture-file-id".into(),
            bytes: vec![1, 2, 3],
        };
        assert_eq!(
            job.mark_audio_chunk_uploaded(&missing_total),
            Err(TransitionError::MissingFinalChunkCount)
        );
    }

    #[test]
    fn rejects_changed_translation_id() {
        let mut job = TranslationJob::new();
        job.start().unwrap();
        job.apply_reply(ProviderReply::Waiting {
            translation_id: "translation-1".into(),
            retry_after: None,
            remaining: None,
        })
        .unwrap();

        assert_eq!(
            job.apply_reply(ProviderReply::Ready {
                translation_id: "translation-2".into(),
                audio_url: "https://example.invalid/audio.mp3".into(),
                used_lively_voice: false,
            }),
            Err(TransitionError::TranslationIdChanged)
        );
    }

    #[test]
    fn cancellation_is_terminal_and_idempotent() {
        let mut job = TranslationJob::new();
        job.start().unwrap();
        job.cancel();
        job.cancel();
        assert_eq!(job.state(), &JobState::Cancelled);
        assert_eq!(
            job.apply_reply(ProviderReply::Failed {
                translation_id: None,
                message: "late response".into(),
            }),
            Err(TransitionError::TerminalState)
        );
    }

    #[test]
    fn rejects_zero_chunks_and_empty_audio() {
        let mut job = TranslationJob::new();
        job.start().unwrap();
        job.apply_reply(ProviderReply::AudioRequested {
            translation_id: "translation-1".into(),
        })
        .unwrap();
        assert_eq!(
            job.begin_audio_upload(Some(0)),
            Err(TransitionError::ZeroChunks)
        );

        job.begin_audio_upload(Some(1)).unwrap();
        let mut empty = chunk(0, 1);
        empty.bytes.clear();
        assert_eq!(
            job.mark_audio_chunk_uploaded(&empty),
            Err(TransitionError::EmptyChunk)
        );
    }
}
