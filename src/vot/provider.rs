//! Yandex VOT protobuf client.
//! The transport is injected; tests use a local mock and never contact Yandex.

use super::{
    AudioChunk, JobState, ProviderReply, TranslationJob, TranslationProvider, TranslationRequest,
    audio::{self, AudioChunkSink, YtDlpAudioStream},
    proto::{
        self, AudioRequest, ChunkAudioInfo, PartialAudioBuffer, SessionRequest, SigningSession,
    },
};
use anyhow::{Context, Result, bail};
use rand::Rng as _;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant, SystemTime},
};
use url::Url;

const DEFAULT_API_ORIGIN: &str = "https://api.browser.yandex.ru";
const COMPONENT_VERSION: &str = "26.11.1.1124";
const CLIENT_KEY_ENV: &str = "STREAMTUBE_VOT_CLIENT_KEY";
/// Public HMAC key published by the current FOSWLY/vot.js shared config.
/// This is protocol configuration, not a user credential; the environment
/// variable remains available as an explicit override when upstream rotates it.
const DEFAULT_CLIENT_KEY: &str = "bt8xH3VOlb4mqf0nqAibnDOoiPlXsisf";
const API_ORIGIN_ENV: &str = "STREAMTUBE_VOT_API_ORIGIN";

const SESSION_PATH: &str = "/session/create";
const CACHE_PATH: &str = "/video-translation/cache";
const TRANSLATION_PATH: &str = "/video-translation/translate";
const AUDIO_PATH: &str = "/video-translation/audio";
pub(crate) const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(10);
pub(crate) const MIN_POLL_INTERVAL: Duration = Duration::from_secs(1);
pub(crate) const MAX_POLL_INTERVAL: Duration = Duration::from_secs(15);
pub(crate) const MAX_SERVER_RETRY_AFTER: Duration = Duration::from_secs(60);
const MAX_CONSECUTIVE_TRANSIENT_RETRIES: usize = 2;
const SESSION_MODULE: &str = "video-translation";
const SESSION_EXPIRY_SKEW: Duration = Duration::from_secs(30);

const VOT_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/154.0.0.0 YaBrowser/26.11.0.0 Safari/537.36";

#[derive(Debug)]
struct RetryableHttpError {
    status: u16,
    retry_after: Option<Duration>,
}

impl std::fmt::Display for RetryableHttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "VOT translation request returned HTTP {}", self.status)
    }
}

impl std::error::Error for RetryableHttpError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransportResponse {
    pub status: u16,
    pub body: Vec<u8>,
    pub retry_after: Option<Duration>,
}

pub(crate) fn compute_poll_delay(
    remaining_time: Option<i32>,
    server_retry_after: Option<Duration>,
) -> Duration {
    if let Some(retry_after) = server_retry_after {
        return retry_after.clamp(MIN_POLL_INTERVAL, MAX_SERVER_RETRY_AFTER);
    }
    match remaining_time {
        Some(seconds) if seconds > 0 => {
            Duration::from_secs(seconds as u64).clamp(MIN_POLL_INTERVAL, MAX_POLL_INTERVAL)
        }
        _ => DEFAULT_POLL_INTERVAL,
    }
}

pub trait BinaryTransport {
    fn send(
        &mut self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: &[u8],
    ) -> Result<TransportResponse>;
}

/// Uses Stream Tube's shared HTTP agent, including its configured proxy and
/// IPv4/IPv6 preference. There is no separate VOT networking configuration.
#[derive(Default)]
pub struct AppHttpTransport;

impl BinaryTransport for AppHttpTransport {
    fn send(
        &mut self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: &[u8],
    ) -> Result<TransportResponse> {
        let (status, body, retry_after) =
            crate::api::http::request_bytes_with_retry_after(method, url, body, headers)?;
        Ok(TransportResponse {
            status,
            body,
            retry_after,
        })
    }
}

pub struct YandexVotClient<T> {
    origin: String,
    client_key: Vec<u8>,
    component_version: String,
    transport: T,
    session: Option<(SigningSession, SystemTime)>,
    active_request: Option<TranslationRequest>,
    active_translation_id: Option<String>,
    api_token: Option<String>,
}

impl YandexVotClient<AppHttpTransport> {
    /// Creates the direct Yandex client using the public upstream HMAC key.
    /// STREAMTUBE_VOT_CLIENT_KEY can override the pinned public constant.
    /// No user OAuth token or other personal credential is required.
    pub fn from_environment() -> Result<Self> {
        let client_key =
            std::env::var(CLIENT_KEY_ENV).unwrap_or_else(|_| DEFAULT_CLIENT_KEY.to_owned());
        let api_origin =
            std::env::var(API_ORIGIN_ENV).unwrap_or_else(|_| DEFAULT_API_ORIGIN.to_owned());
        let client = Self::new(
            &api_origin,
            client_key.into_bytes(),
            COMPONENT_VERSION,
            AppHttpTransport,
        )?;
        Ok(client.with_api_token(super::oauth::load_valid_token()))
    }
}

impl<T: BinaryTransport> YandexVotClient<T> {
    /// The client signing key is injected by the caller. No key is stored in
    /// this module, emitted to logs, or included in diagnostics.
    pub fn new(
        api_origin: &str,
        client_key: impl Into<Vec<u8>>,
        component_version: impl Into<String>,
        transport: T,
    ) -> Result<Self> {
        let parsed = Url::parse(api_origin).context("invalid VOT API origin")?;
        if parsed.scheme() != "https"
            || parsed.host_str().is_none()
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.query().is_some()
            || parsed.fragment().is_some()
            || parsed.path() != "/"
        {
            bail!("VOT API origin must be a plain HTTPS origin");
        }
        let client_key = client_key.into();
        if client_key.is_empty() {
            bail!("VOT signing key is empty");
        }
        let component_version = component_version.into();
        if component_version.trim().is_empty() {
            bail!("VOT component version is empty");
        }
        let origin = parsed.origin().ascii_serialization();

        Ok(Self {
            origin,
            client_key,
            component_version,
            transport,
            session: None,
            active_request: None,
            active_translation_id: None,
            api_token: None,
        })
    }

    pub fn with_api_token(mut self, token: Option<String>) -> Self {
        self.api_token = token.filter(|t| !t.trim().is_empty());
        self
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.origin, path)
    }

    fn base_headers() -> Vec<(String, String)> {
        vec![
            ("User-Agent".into(), VOT_USER_AGENT.into()),
            ("Accept".into(), "application/x-protobuf".into()),
            ("Accept-Language".into(), "en".into()),
            ("Content-Type".into(), "application/x-protobuf".into()),
            ("Pragma".into(), "no-cache".into()),
            ("Cache-Control".into(), "no-cache".into()),
        ]
    }

    fn session_valid(&self, now: SystemTime) -> bool {
        self.session.as_ref().is_some_and(|(_, expires_at)| {
            expires_at
                .duration_since(now)
                .is_ok_and(|remaining| remaining > SESSION_EXPIRY_SKEW)
        })
    }

    fn ensure_session(&mut self) -> Result<SigningSession> {
        let now = SystemTime::now();
        if self.session_valid(now) {
            return Ok(self.session.as_ref().expect("checked").0.clone());
        }

        let mut rng = rand::rng();
        let uuid = format!("{:032X}", rng.random::<u128>());
        let body = SessionRequest {
            uuid: uuid.clone(),
            module: SESSION_MODULE.into(),
        }
        .encode();

        let mut headers = Self::base_headers();
        headers.extend(proto::session_create_headers(&self.client_key, &body));
        let response = self
            .transport
            .send("POST", &self.url(SESSION_PATH), &headers, &body)
            .context("VOT session request failed")?;
        if response.status != 200 {
            bail!("VOT session request returned HTTP {}", response.status);
        }

        let decoded = proto::decode_session_response(&response.body)
            .context("invalid VOT session response")?;
        if decoded.secret_key.is_empty() || decoded.expires <= 0 {
            bail!("VOT session response omitted required session fields");
        }

        let session = SigningSession {
            uuid,
            secret_key: decoded.secret_key,
        };
        let expires_at = now
            .checked_add(Duration::from_secs(decoded.expires as u64))
            .context("VOT session expiry overflow")?;
        self.session = Some((session.clone(), expires_at));
        Ok(session)
    }

    fn validate_video_url(video_url: &str) -> Result<()> {
        let parsed = Url::parse(video_url).context("invalid VOT video URL")?;
        let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
        let is_youtube =
            host == "youtube.com" || host.ends_with(".youtube.com") || host == "youtu.be";
        if parsed.scheme() != "https"
            || !is_youtube
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.port_or_known_default() != Some(443)
        {
            bail!("VOT accepts plain HTTPS YouTube video URLs only");
        }
        Ok(())
    }

    /// Server-side cache availability preflight (`/video-translation/cache`).
    /// Does not return an audio URL or translation ID; callers must still invoke
    /// `/video-translation/translate` to obtain playback state.
    pub(crate) fn check_translation_cache(
        &mut self,
        request: &TranslationRequest,
    ) -> Result<ServerCacheStatus> {
        Self::validate_video_url(&request.video_url)?;
        let body = proto::CacheRequest {
            url: request.video_url.clone(),
            duration: request.duration_secs as f64,
            language: request
                .source_language
                .as_deref()
                .filter(|language| !language.trim().is_empty())
                .unwrap_or("auto")
                .to_owned(),
            response_language: request.target_language.clone(),
        }
        .encode();

        let session = self.ensure_session()?;
        let mut headers = Self::base_headers();
        headers.extend(proto::vtrans_headers(
            &self.client_key,
            &session,
            &self.component_version,
            CACHE_PATH,
            &body,
        ));
        if request.use_lively_voice
            && let Some(token) = self.api_token.as_deref()
        {
            headers.push(("Authorization".to_owned(), format!("OAuth {token}")));
        }

        let response = self
            .transport
            .send("POST", &self.url(CACHE_PATH), &headers, &body)
            .context("VOT cache preflight request failed")?;
        if response.status != 200 {
            bail!("VOT cache preflight returned HTTP {}", response.status);
        }

        let decoded = proto::decode_cache_response(&response.body)
            .context("invalid VOT cache preflight response")?;
        let item = if request.use_lively_voice {
            decoded.cloning
        } else {
            decoded.default
        };
        Ok(match item {
            None => ServerCacheStatus::Missing,
            Some(entry) => match entry.status {
                0 => ServerCacheStatus::Finished,
                2 => ServerCacheStatus::Waiting {
                    remaining_time: entry.remaining_time,
                },
                3 => ServerCacheStatus::Error {
                    message: entry.message,
                },
                other => ServerCacheStatus::Unknown(other),
            },
        })
    }

    fn request_translation(
        &mut self,
        request: &TranslationRequest,
    ) -> Result<(proto::TranslationResponse, Option<Duration>)> {
        Self::validate_video_url(&request.video_url)?;
        let body = proto::TranslationRequest {
            url: request.video_url.clone(),
            device_id: None,
            first_request: true,
            duration: {
                if request.duration_secs == 0 {
                    bail!("VOT video duration must be known before translation");
                }
                request.duration_secs as f64
            },
            unknown0: true,
            language: request
                .source_language
                .as_deref()
                .filter(|language| !language.trim().is_empty())
                .unwrap_or("auto")
                .to_owned(),
            force_source_lang: false,
            unknown1: false,
            translation_help: Vec::new(),
            was_stream: false,
            response_language: request.target_language.clone(),
            unknown2: true,
            config_version: 2,
            bypass_cache: false,
            use_lively_voice: request.use_lively_voice,
            video_title: request.video_title.clone(),
        }
        .encode();

        let session = self.ensure_session()?;
        let mut headers = Self::base_headers();
        headers.extend(proto::vtrans_headers(
            &self.client_key,
            &session,
            &self.component_version,
            TRANSLATION_PATH,
            &body,
        ));
        if request.use_lively_voice {
            if let Some(token) = self.api_token.as_deref() {
                headers.push(("Authorization".to_owned(), format!("OAuth {token}")));
            }
        }
        let response = self
            .transport
            .send("POST", &self.url(TRANSLATION_PATH), &headers, &body)
            .context("VOT translation request failed")?;
        if response.status == 429 || response.status == 503 {
            return Err(RetryableHttpError {
                status: response.status,
                retry_after: response.retry_after,
            }
            .into());
        }
        if response.status != 200 {
            bail!("VOT translation request returned HTTP {}", response.status);
        }

        let decoded = proto::decode_translation_response(&response.body)
            .context("invalid VOT translation response")?;
        if decoded.status != 0 && decoded.status != 7 && decoded.translation_id.is_empty() {
            bail!(
                "VOT translation response omitted its translation ID (http_status={}, status={}, is_lively_voice={}, has_url={}, message={:?})",
                response.status,
                decoded.status,
                decoded.is_lively_voice,
                decoded.url.as_deref().is_some_and(|u| !u.trim().is_empty()),
                decoded.message
            );
        }
        Ok((decoded, response.retry_after))
    }

    fn reply_from_translation(response: proto::TranslationResponse) -> Result<ProviderReply> {
        Self::reply_from_translation_with_auth(response, false, None)
    }

    fn reply_from_translation_with_auth(
        response: proto::TranslationResponse,
        has_api_token: bool,
        server_retry_after: Option<Duration>,
    ) -> Result<ProviderReply> {
        let translation_id = response.translation_id;
        let remaining = response
            .remaining_time
            .filter(|seconds| *seconds >= 0)
            .map(|seconds| Duration::from_secs(seconds as u64));
        let poll_delay = compute_poll_delay(response.remaining_time, server_retry_after);

        match response.status {
            0 => Ok(ProviderReply::Failed {
                translation_id: (!translation_id.is_empty()).then_some(translation_id),
                message: response.message.unwrap_or_else(|| "Yandex reported a translation failure".into()),
            }),
            1 | 5 => {
                let audio_url = response
                    .url
                    .filter(|url| !url.trim().is_empty())
                    .context("Yandex translation response omitted its audio URL")?;
                let parsed_audio_url = Url::parse(&audio_url)
                    .context("Yandex returned an invalid translated-audio URL")?;
                if parsed_audio_url.scheme() != "https"
                    || parsed_audio_url.host_str().is_none()
                    || !parsed_audio_url.username().is_empty()
                    || parsed_audio_url.password().is_some()
                {
                    bail!("Yandex returned a non-HTTPS translated-audio URL");
                }
                if response.remaining_time.is_some_and(|seconds| seconds >= 1) {
                    Ok(ProviderReply::Partial {
                        translation_id,
                        audio_url,
                        retry_after: Some(poll_delay),
                        used_lively_voice: response.is_lively_voice,
                    })
                } else {
                    Ok(ProviderReply::Ready {
                        translation_id,
                        audio_url,
                        used_lively_voice: response.is_lively_voice,
                    })
                }
            }
            2 | 3 => Ok(ProviderReply::Waiting {
                translation_id,
                retry_after: Some(poll_delay),
                remaining,
            }),
            6 => Ok(ProviderReply::AudioRequested { translation_id }),
            7 => {
                if has_api_token {
                    super::oauth::clear_token();
                    bail!("Yandex Live Voices session expired; please sign in again");
                }
                bail!("Yandex Live Voices requires signing in with a Yandex account");
            }
            status => bail!("Yandex returned an unknown translation status {status}"),
        }
    }

    /// Clears translation state but keeps the reusable signed Yandex session.
    pub fn reset_translation(&mut self) {
        self.active_request = None;
        self.active_translation_id = None;
    }

    /// Sends one audio chunk. The outer retry pipeline retries the whole
    /// chunk request with the same index and file ID.
    pub fn upload_chunk(
        &mut self,
        video_url: &str,
        translation_id: &str,
        chunk: &AudioChunk,
    ) -> Result<proto::AudioResponse> {
        Self::validate_video_url(video_url)?;
        if translation_id.trim().is_empty() {
            bail!("VOT translation ID is empty");
        }
        if chunk.bytes.is_empty() {
            bail!("VOT audio chunk is empty");
        }
        if chunk.file_id.trim().is_empty() {
            bail!("VOT audio file ID is empty");
        }
        let chunk_id = i32::try_from(chunk.index).context("VOT chunk index overflow")?;
        let audio_parts_length = if chunk.is_last {
            let count = chunk
                .total_chunks
                .context("final VOT chunk has no total chunk count")?;
            if count != chunk.index + 1 {
                bail!("final VOT chunk count does not match its index");
            }
            i32::try_from(count).context("VOT total chunk count overflow")?
        } else {
            if chunk.total_chunks.is_some() {
                bail!("non-final VOT chunk must not declare the final chunk count");
            }
            0
        };

        let body = AudioRequest {
            translation_id: translation_id.to_owned(),
            url: video_url.to_owned(),
            partial_audio_info: Some(ChunkAudioInfo {
                audio_buffer: PartialAudioBuffer {
                    chunk_id,
                    audio_file: chunk.bytes.clone(),
                },
                audio_parts_length,
                file_id: chunk.file_id.clone(),
                version: 1,
            }),
            audio_info: None,
        }
        .encode();

        let session = self.ensure_session()?;
        let mut headers = Self::base_headers();
        headers.extend(proto::vtrans_headers(
            &self.client_key,
            &session,
            &self.component_version,
            AUDIO_PATH,
            &body,
        ));

        let response = self
            .transport
            .send("PUT", &self.url(AUDIO_PATH), &headers, &body)
            .context("VOT audio upload request failed")?;
        if response.status != 200 {
            bail!("VOT audio upload returned HTTP {}", response.status);
        }

        let decoded = proto::decode_audio_response(&response.body)
            .context("invalid VOT audio upload response")?;
        if decoded.status == 0 {
            bail!("VOT audio upload response reported an unsuccessful status");
        }
        Ok(decoded)
    }

    #[cfg(test)]
    fn captured_session(&self) -> Option<&SigningSession> {
        self.session.as_ref().map(|(session, _)| session)
    }
}

impl<T: BinaryTransport> AudioChunkSink for YandexVotClient<T> {
    fn upload_audio_chunk(
        &mut self,
        video_url: &str,
        translation_id: &str,
        chunk: &AudioChunk,
    ) -> Result<()> {
        let active_request = self
            .active_request
            .as_ref()
            .context("no active VOT translation")?;
        if active_request.video_url != video_url
            || self.active_translation_id.as_deref() != Some(translation_id)
        {
            bail!("audio chunk does not belong to the active VOT translation");
        }
        self.upload_chunk(video_url, translation_id, chunk)
            .map(|_| ())
    }
}

impl<T: BinaryTransport> TranslationProvider for YandexVotClient<T> {
    type Error = anyhow::Error;

    fn begin(&mut self, request: &TranslationRequest) -> Result<ProviderReply, Self::Error> {
        if self.active_request.is_some() {
            bail!("a VOT translation is already active in this client");
        }
        let (response, server_retry_after) = self.request_translation(request)?;
        let reply = Self::reply_from_translation_with_auth(
            response,
            self.api_token.is_some(),
            server_retry_after,
        )?;
        let translation_id = match &reply {
            ProviderReply::Waiting { translation_id, .. }
            | ProviderReply::AudioRequested { translation_id }
            | ProviderReply::Partial { translation_id, .. }
            | ProviderReply::Ready { translation_id, .. } => Some(translation_id.clone()),
            ProviderReply::Failed { translation_id, .. } => translation_id.clone(),
        };
        self.active_request = Some(request.clone());
        self.active_translation_id = translation_id;
        Ok(reply)
    }

    fn upload_audio_chunk(
        &mut self,
        video_url: &str,
        translation_id: &str,
        chunk: &AudioChunk,
    ) -> Result<(), Self::Error> {
        let active_request = self
            .active_request
            .as_ref()
            .context("no active VOT translation")?;
        if active_request.video_url != video_url
            || self.active_translation_id.as_deref() != Some(translation_id)
        {
            bail!("audio chunk does not belong to the active VOT translation");
        }
        self.upload_chunk(video_url, translation_id, chunk)
            .map(|_| ())
    }

    fn poll(
        &mut self,
        video_url: &str,
        translation_id: &str,
    ) -> Result<ProviderReply, Self::Error> {
        let request = self
            .active_request
            .clone()
            .context("no active VOT translation to poll")?;
        if request.video_url != video_url
            || self.active_translation_id.as_deref() != Some(translation_id)
        {
            bail!("poll request does not match the active VOT translation");
        }

        let (response, server_retry_after) = self.request_translation(&request)?;
        if response.translation_id != translation_id {
            bail!("Yandex changed the active translation ID");
        }
        Self::reply_from_translation_with_auth(
            response,
            self.api_token.is_some(),
            server_retry_after,
        )
    }
}

pub fn new_audio_file_id() -> String {
    let mut rng = rand::rng();
    let value = rng.random::<u128>();
    let hex = format!("{value:032x}");
    format!(
        "random-web_abr-{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// Complete the AUDIO_REQUESTED upload path using the app's configured yt-dlp,
/// proxy and address-family settings. This function is not called by the app UI
/// yet; callers must run it on a blocking/background executor.
pub fn upload_audio_requested_video<T: BinaryTransport>(
    client: &mut YandexVotClient<T>,
    video_url: &str,
    source_language: Option<&str>,
    translation_id: &str,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<usize> {
    let mut source = YtDlpAudioStream::spawn_from_app_settings(
        video_url,
        source_language,
        new_audio_file_id(),
        cancel,
    )?;
    audio::upload_audio_stream(
        &mut source,
        client,
        video_url,
        translation_id,
        cancel,
        3,
        Duration::from_millis(1_500),
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ServerCacheStatus {
    Finished,
    Waiting { remaining_time: Option<i32> },
    Error { message: Option<String> },
    Unknown(i32),
    Missing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslatedAudio {
    pub translation_id: String,
    pub audio_url: String,
    pub used_lively_voice: bool,
}

fn should_fallback_to_standard(use_lively_voice: bool, message: &str) -> bool {
    use_lively_voice && message.to_lowercase().contains("обычная озвучка")
}

fn wait_cancellable(cancel: &AtomicBool, duration: Duration) -> Result<()> {
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline {
        if cancel.load(Ordering::SeqCst) {
            bail!("cancelled");
        }
        thread::sleep(
            Duration::from_millis(100).min(deadline.saturating_duration_since(Instant::now())),
        );
    }
    if cancel.load(Ordering::SeqCst) {
        bail!("cancelled");
    }
    Ok(())
}

/// Complete a translation with bounded polling and at most one original-audio
/// upload. Playback invokes this automatically for detected non-Russian videos;
/// this blocking function must run on a background executor, never on GPUI.
pub fn translate_video_with_audio<T: BinaryTransport>(
    client: &mut YandexVotClient<T>,
    request: &TranslationRequest,
    cancel: &AtomicBool,
    max_polls: usize,
) -> Result<TranslatedAudio> {
    translate_video_with_audio_with_sleeper(client, request, cancel, max_polls, wait_cancellable)
}

fn translate_video_with_audio_with_sleeper<T, S>(
    client: &mut YandexVotClient<T>,
    request: &TranslationRequest,
    cancel: &AtomicBool,
    max_polls: usize,
    mut sleeper: S,
) -> Result<TranslatedAudio>
where
    T: BinaryTransport,
    S: FnMut(&AtomicBool, Duration) -> Result<()>,
{
    if max_polls == 0 {
        bail!("VOT translation requires at least one poll");
    }
    if cancel.load(Ordering::SeqCst) {
        bail!("cancelled");
    }
    YandexVotClient::<T>::validate_video_url(&request.video_url)?;
    let mut job = TranslationJob::new();
    job.start()
        .map_err(|_| anyhow::anyhow!("could not start VOT job"))?;
    // Fail-soft server-side cache preflight (L2). Never blocks or breaks normal translation.
    let _ = client.check_translation_cache(request);
    if cancel.load(Ordering::SeqCst) {
        bail!("cancelled");
    }

    let mut consecutive_transient_errors = 0usize;
    let first_reply = loop {
        match client.begin(request) {
            Ok(reply) => {
                consecutive_transient_errors = 0;
                break reply;
            }
            Err(err) => {
                if let Some(retryable) = err.downcast_ref::<RetryableHttpError>()
                    && consecutive_transient_errors < MAX_CONSECUTIVE_TRANSIENT_RETRIES
                {
                    consecutive_transient_errors += 1;
                    let delay = compute_poll_delay(None, retryable.retry_after);
                    sleeper(cancel, delay)?;
                    continue;
                }
                return Err(err);
            }
        }
    };
    job.apply_reply(first_reply)
        .map_err(|_| anyhow::anyhow!("invalid initial VOT state transition"))?;

    let mut audio_provided = false;
    let mut poll_immediately = false;
    let mut polls = 0usize;

    loop {
        if cancel.load(Ordering::SeqCst) {
            job.cancel();
            bail!("cancelled");
        }

        match job.state().clone() {
            JobState::Ready {
                translation_id,
                audio_url,
                used_lively_voice,
            } => {
                return Ok(TranslatedAudio {
                    translation_id,
                    audio_url,
                    used_lively_voice,
                });
            }
            JobState::Failed { message, .. } => {
                if should_fallback_to_standard(request.use_lively_voice, &message) {
                    client.reset_translation();
                    let mut standard_request = request.clone();
                    standard_request.use_lively_voice = false;
                    return translate_video_with_audio_with_sleeper(
                        client,
                        &standard_request,
                        cancel,
                        max_polls,
                        sleeper,
                    );
                }
                bail!("{message}");
            }
            JobState::Cancelled => bail!("cancelled"),
            JobState::AudioRequested { translation_id } => {
                if audio_provided {
                    bail!("Yandex requested original audio more than once");
                }
                audio_provided = true;
                let mut source = YtDlpAudioStream::spawn_from_app_settings(
                    &request.video_url,
                    request.source_language.as_deref(),
                    new_audio_file_id(),
                    cancel,
                )?;
                job.begin_audio_upload(None)
                    .map_err(|_| anyhow::anyhow!("invalid VOT audio-upload transition"))?;
                audio::upload_audio_stream_with_callback(
                    &mut source,
                    client,
                    &request.video_url,
                    &translation_id,
                    cancel,
                    3,
                    Duration::from_millis(1_500),
                    |chunk| {
                        job.mark_audio_chunk_uploaded(chunk)
                            .map_err(|_| anyhow::anyhow!("invalid VOT audio-chunk transition"))
                    },
                )?;
                // The CLI re-requests translation immediately after all chunks have
                // been accepted; waiting for the normal polling interval is unnecessary.
                poll_immediately = true;
            }
            JobState::Waiting {
                translation_id,
                retry_after,
                ..
            }
            | JobState::Partial {
                translation_id,
                retry_after,
                ..
            } => {
                if polls >= max_polls {
                    bail!("VOT translation exceeded the configured poll limit");
                }
                if !poll_immediately {
                    sleeper(cancel, retry_after.unwrap_or(DEFAULT_POLL_INTERVAL))?;
                }
                poll_immediately = false;
                polls += 1;
                let reply = match client.poll(&request.video_url, &translation_id) {
                    Ok(reply) => {
                        consecutive_transient_errors = 0;
                        reply
                    }
                    Err(err) => {
                        if let Some(retryable) = err.downcast_ref::<RetryableHttpError>()
                            && consecutive_transient_errors < MAX_CONSECUTIVE_TRANSIENT_RETRIES
                        {
                            consecutive_transient_errors += 1;
                            let delay = compute_poll_delay(None, retryable.retry_after);
                            sleeper(cancel, delay)?;
                            poll_immediately = true;
                            continue;
                        }
                        return Err(err);
                    }
                };
                job.apply_reply(reply)
                    .map_err(|_| anyhow::anyhow!("invalid VOT polling state transition"))?;
            }
            JobState::Idle | JobState::Requesting | JobState::UploadingAudio { .. } => {
                bail!("VOT job stopped in a non-pollable state");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct MockTransport {
        responses: VecDeque<TransportResponse>,
        requests: Vec<(String, String, Vec<(String, String)>, Vec<u8>)>,
    }

    impl BinaryTransport for MockTransport {
        fn send(
            &mut self,
            method: &str,
            url: &str,
            headers: &[(String, String)],
            body: &[u8],
        ) -> Result<TransportResponse> {
            self.requests.push((
                method.to_owned(),
                url.to_owned(),
                headers.to_vec(),
                body.to_vec(),
            ));
            self.responses.pop_front().context("no mock response")
        }
    }

    fn mock_client() -> YandexVotClient<MockTransport> {
        YandexVotClient::new(
            "https://api.example.invalid",
            b"fixture-client-key".to_vec(),
            "26.11.1.1124",
            MockTransport {
                responses: VecDeque::from([
                    TransportResponse {
                        status: 200,
                        body: vec![
                            0x0a, 0x08, b's', b'e', b's', b's', b'i', b'o', b'n', b'k', 0x10, 0x3c,
                        ],
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 200,
                        body: vec![0x08, 0x02],
                        retry_after: None,
                    },
                ]),
                requests: Vec::new(),
            },
        )
        .unwrap()
    }

    #[test]
    fn status_7_distinguishes_missing_token_from_expired_token_and_never_falls_back() {
        let body = translation_response(7, "", None);
        let resp_no_tok = proto::decode_translation_response(&body).unwrap();
        let err_no_tok = YandexVotClient::<MockTransport>::reply_from_translation_with_auth(
            resp_no_tok,
            false,
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(err_no_tok.contains("requires signing in"));
        assert!(!should_fallback_to_standard(true, &err_no_tok));

        let resp_with_tok = proto::decode_translation_response(&body).unwrap();
        let err_with_tok = YandexVotClient::<MockTransport>::reply_from_translation_with_auth(
            resp_with_tok,
            true,
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(err_with_tok.contains("session expired"));
        assert!(!should_fallback_to_standard(true, &err_with_tok));
    }

    #[test]
    fn api_token_header_is_isolated_to_live_voices_translation_requests() {
        let mut live_client = mock_client().with_api_token(Some("oauth-tok-123".into()));
        let mut req = TranslationRequest {
            video_id: "vid".into(),
            video_url: "https://www.youtube.com/watch?v=vid".into(),
            duration_secs: 60,
            source_language: Some("en".into()),
            target_language: "ru".into(),
            use_lively_voice: true,
            video_title: "Test".into(),
        };
        let _ = live_client.begin(&req);
        // Session creation must NOT carry Authorization
        assert!(!live_client.transport.requests[0]
            .2
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("authorization")));
        // Live Voices translation MUST carry Authorization: OAuth <token>
        assert!(live_client.transport.requests[1]
            .2
            .iter()
            .any(|(k, v)| k == "Authorization" && v == "OAuth oauth-tok-123"));

        // Standard Voices must NOT carry Authorization even when token is configured
        req.use_lively_voice = false;
        let mut std_client = mock_client().with_api_token(Some("oauth-tok-123".into()));
        let _ = std_client.begin(&req);
        assert!(!std_client.transport.requests[1]
            .2
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("authorization")));
    }

    #[test]
    fn failed_response_without_translation_id_preserves_message() {
        let mut body = translation_response(0, "", None);
        let msg = "Возникла ошибка при переводе, попробуйте позже".as_bytes();
        body.push(0x4A); // field 9 (message), wire type 2 (length-delimited)
        body.push(msg.len() as u8);
        body.extend_from_slice(msg);
        let response = proto::decode_translation_response(&body).unwrap();
        let reply = YandexVotClient::<MockTransport>::reply_from_translation(response).unwrap();
        assert!(matches!(
            reply,
            ProviderReply::Failed {
                translation_id: None,
                ref message,
            } if message == "Возникла ошибка при переводе, попробуйте позже"
        ));
    }

    #[test]
    fn live_voice_fallback_is_limited_to_explicit_standard_voice_message() {
        assert!(should_fallback_to_standard(true, "Live voice unavailable; обычная озвучка доступна"));
        assert!(!should_fallback_to_standard(false, "обычная озвучка доступна"));
        assert!(!should_fallback_to_standard(true, "Yandex requires an authenticated session"));
        assert!(!should_fallback_to_standard(true, "network timeout"));
    }

    #[test]
    fn ready_response_propagates_lively_voice_flag() {
        let mut body = translation_response(1, "translation-live", Some("https://example.invalid/live.mp3"));
        body.extend_from_slice(&[0x50, 0x01]);
        let response = proto::decode_translation_response(&body).unwrap();
        let reply = YandexVotClient::<MockTransport>::reply_from_translation(response).unwrap();
        assert!(matches!(
            reply,
            ProviderReply::Ready { used_lively_voice: true, .. }
        ));
    }

    #[test]
    fn origin_normalization_does_not_duplicate_scheme_and_preserves_port() {
        let standard = YandexVotClient::new(
            "https://api.example.invalid",
            b"fixture-client-key".to_vec(),
            "26.11.1.1124",
            MockTransport::default(),
        )
        .unwrap();
        assert_eq!(standard.origin, "https://api.example.invalid");
        assert_eq!(
            standard.url(SESSION_PATH),
            "https://api.example.invalid/session/create"
        );

        let custom_port = YandexVotClient::new(
            "https://api.example.invalid:8443/",
            b"fixture-client-key".to_vec(),
            "26.11.1.1124",
            MockTransport::default(),
        )
        .unwrap();
        assert_eq!(custom_port.origin, "https://api.example.invalid:8443");
    }

    #[test]
    fn session_and_audio_upload_use_signed_protobuf_requests() {
        let mut client = mock_client();
        let chunk = AudioChunk {
            index: 0,
            total_chunks: Some(1),
            is_last: true,
            file_id: "random-web_abr-test".into(),
            bytes: vec![7, 8, 9],
        };
        let response = client
            .upload_chunk("https://youtu.be/example", "translation-fixture", &chunk)
            .unwrap();
        assert_eq!(response.status, 2);
        assert_eq!(client.captured_session().unwrap().secret_key, "sessionk");

        let transport = &client.transport;
        assert_eq!(transport.requests.len(), 2);
        assert_eq!(transport.requests[0].0, "POST");
        assert!(transport.requests[0].1.ends_with(SESSION_PATH));
        assert_eq!(transport.requests[1].0, "PUT");
        assert!(transport.requests[1].1.ends_with(AUDIO_PATH));

        let create_headers = &transport.requests[0].2;
        assert!(
            create_headers
                .iter()
                .any(|(name, value)| { name == "Vtrans-Signature" && value.len() == 64 })
        );
        let upload_headers = &transport.requests[1].2;
        assert!(
            upload_headers
                .iter()
                .any(|(name, value)| { name == "Vtrans-Signature" && value.len() == 64 })
        );
        assert!(
            upload_headers
                .iter()
                .any(|(name, value)| { name == "Sec-Vtrans-Sk" && value == "sessionk" })
        );
        assert!(upload_headers.iter().any(|(name, value)| {
            name == "Sec-Vtrans-Token" && value.ends_with(":/video-translation/audio:26.11.1.1124")
        }));

        let expected = AudioRequest {
            translation_id: "translation-fixture".into(),
            url: "https://youtu.be/example".into(),
            partial_audio_info: Some(ChunkAudioInfo {
                audio_buffer: PartialAudioBuffer {
                    chunk_id: 0,
                    audio_file: vec![7, 8, 9],
                },
                audio_parts_length: 1,
                file_id: "random-web_abr-test".into(),
                version: 1,
            }),
            audio_info: None,
        }
        .encode();
        assert_eq!(transport.requests[1].3, expected);
    }

    fn translation_response(status: u8, translation_id: &str, audio_url: Option<&str>) -> Vec<u8> {
        let mut body = Vec::new();
        if let Some(url) = audio_url {
            body.extend_from_slice(&[0x0a, url.len() as u8]);
            body.extend_from_slice(url.as_bytes());
        }
        body.extend_from_slice(&[0x20, status, 0x3a, translation_id.len() as u8]);
        body.extend_from_slice(translation_id.as_bytes());
        body
    }

    #[test]
    fn audio_requested_translation_uploads_then_poll_reaches_ready() {
        let video_url = "https://www.youtube.com/watch?v=fixture-video";
        let translation_id = "translation-fixture";
        let target_url = "https://example.invalid/voice.mp3";
        let mut client = YandexVotClient::new(
            "https://api.example.invalid",
            b"fixture-client-key".to_vec(),
            "26.11.1.1124",
            MockTransport {
                responses: VecDeque::from([
                    TransportResponse {
                        status: 200,
                        body: vec![
                            0x0a, 0x08, b's', b'e', b's', b's', b'i', b'o', b'n', b'k', 0x10, 0x3c,
                        ],
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 200,
                        body: translation_response(6, translation_id, None),
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 200,
                        body: vec![0x08, 0x02],
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 200,
                        body: translation_response(1, translation_id, Some(target_url)),
                        retry_after: None,
                    },
                ]),
                requests: Vec::new(),
            },
        )
        .unwrap();

        let request = TranslationRequest {
            video_id: "fixture-video".into(),
            video_url: video_url.into(),
            duration_secs: 120,
            source_language: None,
            target_language: "ru".into(),
            use_lively_voice: false,
            video_title: "Offline fixture".into(),
        };
        let mut job = crate::vot::TranslationJob::new();
        job.start().unwrap();

        let first = TranslationProvider::begin(&mut client, &request).unwrap();
        assert!(matches!(
            first,
            ProviderReply::AudioRequested { translation_id: ref id } if id == translation_id
        ));
        job.apply_reply(first).unwrap();
        job.begin_audio_upload(None).unwrap();

        let chunk = AudioChunk {
            index: 0,
            total_chunks: Some(1),
            is_last: true,
            file_id: "random-web_abr-fixture".into(),
            bytes: vec![1, 2, 3, 4],
        };
        TranslationProvider::upload_audio_chunk(&mut client, video_url, translation_id, &chunk)
            .unwrap();
        job.mark_audio_chunk_uploaded(&chunk).unwrap();
        assert!(matches!(job.state(), crate::vot::JobState::Waiting { .. }));

        let ready = TranslationProvider::poll(&mut client, video_url, translation_id).unwrap();
        job.apply_reply(ready).unwrap();
        assert!(matches!(
            job.state(),
            crate::vot::JobState::Ready { audio_url, .. } if audio_url == target_url
        ));

        let requests = &client.transport.requests;
        assert_eq!(requests.len(), 4);
        assert_eq!(requests[0].0, "POST");
        assert!(requests[0].1.ends_with(SESSION_PATH));
        assert_eq!(requests[1].0, "POST");
        assert!(requests[1].1.ends_with(TRANSLATION_PATH));
        assert_eq!(requests[2].0, "PUT");
        assert!(requests[2].1.ends_with(AUDIO_PATH));
        assert_eq!(requests[3].0, "POST");
        assert!(requests[3].1.ends_with(TRANSLATION_PATH));

        let expected_translation = proto::TranslationRequest {
            url: video_url.into(),
            device_id: None,
            first_request: true,
            duration: 120.0,
            unknown0: true,
            language: "auto".into(),
            force_source_lang: false,
            unknown1: false,
            translation_help: Vec::new(),
            was_stream: false,
            response_language: "ru".into(),
            unknown2: true,
            config_version: 2,
            bypass_cache: false,
            use_lively_voice: false,
            video_title: "Offline fixture".into(),
        }
        .encode();
        assert_eq!(requests[1].3, expected_translation);
        assert_eq!(requests[3].3, expected_translation);
        for index in [1usize, 2, 3] {
            assert!(
                requests[index]
                    .2
                    .iter()
                    .any(|(name, value)| { name == "Vtrans-Signature" && value.len() == 64 })
            );
        }
    }

    #[test]
    fn rejects_non_https_api_origins_and_empty_client_key() {
        assert!(
            YandexVotClient::new(
                "http://api.example.invalid",
                b"x".to_vec(),
                "v1",
                MockTransport::default()
            )
            .is_err()
        );
        assert!(
            YandexVotClient::new(
                "https://api.example.invalid",
                Vec::new(),
                "v1",
                MockTransport::default()
            )
            .is_err()
        );
    }

    #[test]
    fn generated_file_ids_follow_vot_cli_prefix_and_uuid_shape() {
        let id = new_audio_file_id();
        assert!(id.starts_with("random-web_abr-"));
        assert_eq!(id.len(), "random-web_abr-".len() + 36);
    }

    #[test]
    #[ignore = "diagnostic GET only; no video URL or audio"]
    fn live_yandex_http_agent_root_probe() {
        match crate::api::http::get_bytes("https://api.browser.yandex.ru/", &[]) {
            Ok(_) => {}
            Err(error) if format!("{error:#}").contains("HTTP 404") => {}
            Err(error) => panic!("shared HTTP agent connectivity failed: {error:#}"),
        }
    }

    #[test]
    #[ignore = "diagnostic POST with one invalid byte; no video URL or audio"]
    fn live_yandex_http_agent_binary_post_probe() {
        let headers = vec![
            ("User-Agent".into(), VOT_USER_AGENT.into()),
            ("Accept".into(), "application/x-protobuf".into()),
            ("Accept-Language".into(), "en".into()),
            ("Content-Type".into(), "application/x-protobuf".into()),
            ("Pragma".into(), "no-cache".into()),
            ("Cache-Control".into(), "no-cache".into()),
        ];
        let (status, _) = crate::api::http::request_bytes(
            "POST",
            "https://api.browser.yandex.ru/session/create",
            b"x",
            &headers,
        )
        .expect("shared HTTP agent should complete the diagnostic POST");
        assert_eq!(status, 400);
    }

    #[test]
    #[ignore = "live Yandex session handshake; sends only a random UUID, no video URL or audio"]
    fn live_yandex_session_create_smoke() {
        let mut client = YandexVotClient::new(
            DEFAULT_API_ORIGIN,
            DEFAULT_CLIENT_KEY.as_bytes().to_vec(),
            COMPONENT_VERSION,
            AppHttpTransport,
        )
        .expect("pinned public VOT configuration should be valid");

        let session = client
            .ensure_session()
            .expect("Yandex should accept the current signed session request");
        assert_eq!(session.uuid.len(), 32);
        assert!(!session.secret_key.is_empty());
    }

    #[test]
    #[ignore = "diagnostic dual-stack live session handshake; sends only a random UUID"]
    fn live_yandex_session_create_smoke_dual_stack() {
        crate::store::update_settings(|settings| settings.ipv4_only = false);
        let mut client = YandexVotClient::new(
            DEFAULT_API_ORIGIN,
            DEFAULT_CLIENT_KEY.as_bytes().to_vec(),
            COMPONENT_VERSION,
            AppHttpTransport,
        )
        .expect("pinned public VOT configuration should be valid");

        let session = client
            .ensure_session()
            .expect("Yandex should accept the current signed session request");
        assert_eq!(session.uuid.len(), 32);
        assert!(!session.secret_key.is_empty());
    }

    fn translation_response_with_remaining(
        status: u8,
        translation_id: &str,
        audio_url: Option<&str>,
        remaining_time: i32,
    ) -> Vec<u8> {
        let mut body = translation_response(status, translation_id, audio_url);
        body.push(0x28); // field 5 (remaining_time), varint
        let mut v = remaining_time as i64 as u64;
        while v >= 0x80 {
            body.push(v as u8 | 0x80);
            v >>= 7;
        }
        body.push(v as u8);
        body
    }

    #[test]
    fn poll_delay_uses_10s_default_15s_cap_and_respects_server_retry_after() {
        assert_eq!(compute_poll_delay(None, None), Duration::from_secs(10));
        assert_eq!(compute_poll_delay(Some(0), None), Duration::from_secs(10));
        assert_eq!(compute_poll_delay(Some(-5), None), Duration::from_secs(10));
        assert_eq!(compute_poll_delay(Some(5), None), Duration::from_secs(5));
        assert_eq!(compute_poll_delay(Some(15), None), Duration::from_secs(15));
        assert_eq!(compute_poll_delay(Some(600), None), Duration::from_secs(15));
        assert_eq!(
            compute_poll_delay(Some(600), Some(Duration::from_secs(22))),
            Duration::from_secs(22)
        );
        assert_eq!(
            compute_poll_delay(Some(5), Some(Duration::from_secs(0))),
            Duration::from_secs(1)
        );
        assert_eq!(
            compute_poll_delay(None, Some(Duration::from_secs(300))),
            Duration::from_secs(60)
        );
    }

    #[test]
    fn polling_loop_uses_adaptive_intervals_and_server_retry_after() {
        let translation_id = "tid-poll";
        let target_url = "https://example.invalid/ready.mp3";
        let mut client = YandexVotClient::new(
            "https://api.example.invalid",
            b"fixture-client-key".to_vec(),
            "26.11.1.1124",
            MockTransport {
                responses: VecDeque::from([
                    TransportResponse {
                        status: 200,
                        body: vec![
                            0x0a, 0x08, b's', b'e', b's', b's', b'i', b'o', b'n', b'k', 0x10, 0x3c,
                        ],
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 200,
                        body: Vec::new(),
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 200,
                        body: translation_response_with_remaining(2, translation_id, None, 0),
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 200,
                        body: translation_response_with_remaining(3, translation_id, None, 120),
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 200,
                        body: translation_response_with_remaining(2, translation_id, None, 4),
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 200,
                        body: translation_response_with_remaining(2, translation_id, None, 5),
                        retry_after: Some(Duration::from_secs(25)),
                    },
                    TransportResponse {
                        status: 200,
                        body: translation_response(1, translation_id, Some(target_url)),
                        retry_after: None,
                    },
                ]),
                requests: Vec::new(),
            },
        )
        .unwrap();

        let request = TranslationRequest {
            video_id: "poll-vid".into(),
            video_url: "https://www.youtube.com/watch?v=poll-vid".into(),
            duration_secs: 180,
            source_language: Some("en".into()),
            target_language: "ru".into(),
            use_lively_voice: false,
            video_title: "Poll fixture".into(),
        };
        let mut sleeps = Vec::new();
        let translated = translate_video_with_audio_with_sleeper(
            &mut client,
            &request,
            &AtomicBool::new(false),
            10,
            |_, d| {
                sleeps.push(d);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(translated.audio_url, target_url);
        assert_eq!(
            sleeps,
            vec![
                Duration::from_secs(10),
                Duration::from_secs(15),
                Duration::from_secs(4),
                Duration::from_secs(25),
            ]
        );
    }

    #[test]
    fn transient_http_429_and_503_retry_bounded_with_retry_after_and_prevent_storms() {
        let request = TranslationRequest {
            video_id: "retry-vid".into(),
            video_url: "https://www.youtube.com/watch?v=retry-vid".into(),
            duration_secs: 60,
            source_language: Some("en".into()),
            target_language: "ru".into(),
            use_lively_voice: false,
            video_title: "Retry fixture".into(),
        };

        // Recovery case: 429 on begin, waiting, 503 on poll, then ready.
        let mut client = YandexVotClient::new(
            "https://api.example.invalid",
            b"fixture-client-key".to_vec(),
            "26.11.1.1124",
            MockTransport {
                responses: VecDeque::from([
                    TransportResponse {
                        status: 200,
                        body: vec![
                            0x0a, 0x08, b's', b'e', b's', b's', b'i', b'o', b'n', b'k', 0x10, 0x3c,
                        ],
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 200,
                        body: Vec::new(),
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 429,
                        body: Vec::new(),
                        retry_after: Some(Duration::from_secs(18)),
                    },
                    TransportResponse {
                        status: 200,
                        body: translation_response_with_remaining(2, "tid-r", None, 6),
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 503,
                        body: Vec::new(),
                        retry_after: Some(Duration::from_secs(12)),
                    },
                    TransportResponse {
                        status: 200,
                        body: translation_response(1, "tid-r", Some("https://example.invalid/ok.mp3")),
                        retry_after: None,
                    },
                ]),
                requests: Vec::new(),
            },
        )
        .unwrap();
        let mut sleeps = Vec::new();
        let ok = translate_video_with_audio_with_sleeper(
            &mut client,
            &request,
            &AtomicBool::new(false),
            10,
            |_, d| {
                sleeps.push(d);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(ok.audio_url, "https://example.invalid/ok.mp3");
        assert_eq!(
            sleeps,
            vec![
                Duration::from_secs(18),
                Duration::from_secs(6),
                Duration::from_secs(12),
            ]
        );

        // Storm-prevention case: 3 consecutive 429s must stop after 2 retries.
        let mut storm_client = YandexVotClient::new(
            "https://api.example.invalid",
            b"fixture-client-key".to_vec(),
            "26.11.1.1124",
            MockTransport {
                responses: VecDeque::from([
                    TransportResponse {
                        status: 200,
                        body: vec![
                            0x0a, 0x08, b's', b'e', b's', b's', b'i', b'o', b'n', b'k', 0x10, 0x3c,
                        ],
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 200,
                        body: Vec::new(),
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 429,
                        body: Vec::new(),
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 429,
                        body: Vec::new(),
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 429,
                        body: Vec::new(),
                        retry_after: None,
                    },
                ]),
                requests: Vec::new(),
            },
        )
        .unwrap();
        let mut storm_sleeps = Vec::new();
        let err = translate_video_with_audio_with_sleeper(
            &mut storm_client,
            &request,
            &AtomicBool::new(false),
            10,
            |_, d| {
                storm_sleeps.push(d);
                Ok(())
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("HTTP 429"));
        assert_eq!(
            storm_sleeps,
            vec![Duration::from_secs(10), Duration::from_secs(10)]
        );
    }

    #[test]
    fn partial_reply_uses_adaptive_poll_delay_until_ready() {
        let mut client = YandexVotClient::new(
            "https://api.example.invalid",
            b"fixture-client-key".to_vec(),
            "26.11.1.1124",
            MockTransport {
                responses: VecDeque::from([
                    TransportResponse {
                        status: 200,
                        body: vec![
                            0x0a, 0x08, b's', b'e', b's', b's', b'i', b'o', b'n', b'k', 0x10, 0x3c,
                        ],
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 200,
                        body: Vec::new(),
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 200,
                        body: translation_response_with_remaining(
                            5,
                            "tid-p",
                            Some("https://example.invalid/part.mp3"),
                            90,
                        ),
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 200,
                        body: translation_response(1, "tid-p", Some("https://example.invalid/final.mp3")),
                        retry_after: None,
                    },
                ]),
                requests: Vec::new(),
            },
        )
        .unwrap();
        let request = TranslationRequest {
            video_id: "part-vid".into(),
            video_url: "https://www.youtube.com/watch?v=part-vid".into(),
            duration_secs: 300,
            source_language: Some("en".into()),
            target_language: "ru".into(),
            use_lively_voice: false,
            video_title: "Partial fixture".into(),
        };
        let mut sleeps = Vec::new();
        let done = translate_video_with_audio_with_sleeper(
            &mut client,
            &request,
            &AtomicBool::new(false),
            5,
            |_, d| {
                sleeps.push(d);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(done.audio_url, "https://example.invalid/final.mp3");
        assert_eq!(sleeps, vec![Duration::from_secs(15)]);
    }

    #[test]
    fn cache_preflight_reads_default_and_cloning_independently_and_isolates_oauth() {
        let payload = vec![
            0x0a, 0x02, 0x08, 0x00, // default: status=0 (finished)
            0x12, 0x04, 0x08, 0x02, 0x10, 0x14, // cloning: status=2 (waiting), remaining=20
        ];
        let mut std_client = YandexVotClient::new(
            "https://api.example.invalid",
            b"fixture-client-key".to_vec(),
            "26.11.1.1124",
            MockTransport {
                responses: VecDeque::from([
                    TransportResponse {
                        status: 200,
                        body: vec![
                            0x0a, 0x08, b's', b'e', b's', b's', b'i', b'o', b'n', b'k', 0x10, 0x3c,
                        ],
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 200,
                        body: payload.clone(),
                        retry_after: None,
                    },
                ]),
                requests: Vec::new(),
            },
        )
        .unwrap()
        .with_api_token(Some("oauth-live-only".into()));

        let mut req = TranslationRequest {
            video_id: "cache-vid".into(),
            video_url: "https://www.youtube.com/watch?v=cache-vid".into(),
            duration_secs: 90,
            source_language: Some("en".into()),
            target_language: "ru".into(),
            use_lively_voice: false,
            video_title: "Cache fixture".into(),
        };
        assert_eq!(
            std_client.check_translation_cache(&req).unwrap(),
            ServerCacheStatus::Finished
        );
        // Standard cache preflight MUST NOT carry Authorization.
        assert!(!std_client.transport.requests[1]
            .2
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("authorization")));

        // Live cache preflight reads cloning entry and carries Authorization.
        req.use_lively_voice = true;
        std_client.transport.responses.push_back(TransportResponse {
            status: 200,
            body: payload,
            retry_after: None,
        });
        assert_eq!(
            std_client.check_translation_cache(&req).unwrap(),
            ServerCacheStatus::Waiting {
                remaining_time: Some(20)
            }
        );
        assert!(std_client.transport.requests[2]
            .2
            .iter()
            .any(|(k, v)| k == "Authorization" && v == "OAuth oauth-live-only"));
    }

    #[test]
    fn cache_preflight_is_fail_soft_on_http_error_and_proceeds_to_translate() {
        let target_url = "https://example.invalid/ok.mp3";
        let mut client = YandexVotClient::new(
            "https://api.example.invalid",
            b"fixture-client-key".to_vec(),
            "26.11.1.1124",
            MockTransport {
                responses: VecDeque::from([
                    TransportResponse {
                        status: 200,
                        body: vec![
                            0x0a, 0x08, b's', b'e', b's', b's', b'i', b'o', b'n', b'k', 0x10, 0x3c,
                        ],
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 503,
                        body: Vec::new(),
                        retry_after: None,
                    },
                    TransportResponse {
                        status: 200,
                        body: translation_response(1, "tid-soft", Some(target_url)),
                        retry_after: None,
                    },
                ]),
                requests: Vec::new(),
            },
        )
        .unwrap();

        let req = TranslationRequest {
            video_id: "soft-vid".into(),
            video_url: "https://www.youtube.com/watch?v=soft-vid".into(),
            duration_secs: 60,
            source_language: Some("en".into()),
            target_language: "ru".into(),
            use_lively_voice: false,
            video_title: "Soft fixture".into(),
        };
        let done = translate_video_with_audio_with_sleeper(
            &mut client,
            &req,
            &AtomicBool::new(false),
            5,
            |_, _| Ok(()),
        )
        .unwrap();
        assert_eq!(done.audio_url, target_url);
    }

}
