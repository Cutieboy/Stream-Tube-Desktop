//! Bounded yt-dlp stdout streaming for VOT audio upload.
//! Compiled only for tests or the opt-in `native-vot` Cargo feature.

use super::AudioChunk;
use anyhow::{Context, Result, anyhow, bail};
use std::{
    io::{self, Read},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const STDERR_TAIL_LIMIT: usize = 4 * 1024;
const PROCESS_EXIT_GRACE: Duration = Duration::from_secs(15);
const RECEIVE_POLL: Duration = Duration::from_millis(100);
const MAX_CHUNK_SIZE: usize = 16 * 1024 * 1024;
pub const VOT_MIN_CHUNK_SIZE: usize = 5_295_308;

pub struct YtDlpAudioStream<'a> {
    child: Option<Child>,
    receiver: Option<Receiver<io::Result<Vec<u8>>>>,
    stdout_worker: Option<JoinHandle<()>>,
    stderr_worker: Option<JoinHandle<Vec<u8>>>,
    cancel: &'a AtomicBool,
    pending: Option<Vec<u8>>,
    next_index: usize,
    file_id: String,
    finished: bool,
}

impl<'a> YtDlpAudioStream<'a> {
    /// Resolves the app's configured yt-dlp binary, proxy and IPv4 preference.
    /// No downloader-specific settings are duplicated for VOT.
    pub fn spawn_from_app_settings(
        url: &str,
        source_language: Option<&str>,
        file_id: String,
        cancel: &'a AtomicBool,
    ) -> Result<Self> {
        let binary = crate::api::streams::ytdlp_path()
            .context("yt-dlp is not configured or could not be found")?;
        let settings = crate::store::settings_snapshot();
        let proxy = crate::store::proxy_setting();
        Self::spawn(
            &binary,
            url,
            source_language,
            proxy.as_deref(),
            settings.ipv4_only,
            VOT_MIN_CHUNK_SIZE,
            file_id,
            cancel,
        )
    }

    /// Starts yt-dlp with the VOT CLI's original-audio selection and stdout mode.
    /// Proxy and IPv4 behavior are supplied by the caller from app settings.
    pub fn spawn(
        binary_path: &str,
        url: &str,
        source_language: Option<&str>,
        proxy: Option<&str>,
        force_ipv4: bool,
        chunk_size: usize,
        file_id: String,
        cancel: &'a AtomicBool,
    ) -> Result<Self> {
        if chunk_size < VOT_MIN_CHUNK_SIZE || chunk_size > MAX_CHUNK_SIZE {
            bail!("invalid VOT chunk size: {chunk_size}");
        }
        if file_id.trim().is_empty() {
            bail!("VOT audio file ID must not be empty");
        }

        let language = source_language.filter(|value| !value.is_empty() && *value != "auto");
        let format = if let Some(language) = language {
            if !language
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                bail!("invalid source language code");
            }
            format!("ba[language^={language}]/ba")
        } else {
            "ba".to_owned()
        };

        let mut command = Command::new(binary_path);
        command.args([
            "-f",
            &format,
            "-S",
            "lang,+size,+br",
            "-o",
            "-",
            "--no-playlist",
            "--no-part",
            "--quiet",
            "--no-warnings",
            "--no-progress",
        ]);
        if let Some(proxy) = proxy.filter(|value| !value.trim().is_empty()) {
            command.arg("--proxy").arg(proxy);
        }
        if force_ipv4 {
            command.arg("--force-ipv4");
        }
        command.arg(url);
        Self::from_command(command, chunk_size, file_id, cancel)
    }

    fn from_command(
        mut command: Command,
        chunk_size: usize,
        file_id: String,
        cancel: &'a AtomicBool,
    ) -> Result<Self> {
        if chunk_size == 0 || chunk_size > MAX_CHUNK_SIZE {
            bail!("invalid audio chunk size: {chunk_size}");
        }
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }

        let mut child = command.spawn().context("failed to start yt-dlp")?;
        let stdout = child.stdout.take().context("yt-dlp stdout was not piped")?;
        let stderr = child.stderr.take().context("yt-dlp stderr was not piped")?;
        let (sender, receiver) = mpsc::sync_channel(1);

        let stdout_worker = thread::spawn(move || {
            let mut stdout = stdout;
            loop {
                let mut buffer = vec![0u8; chunk_size];
                let mut used = 0usize;
                let mut eof = false;
                while used < chunk_size {
                    match stdout.read(&mut buffer[used..]) {
                        Ok(0) => {
                            eof = true;
                            break;
                        }
                        Ok(read) => used += read,
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                        Err(error) => {
                            let _ = sender.send(Err(error));
                            return;
                        }
                    }
                }
                if used == 0 {
                    break;
                }
                buffer.truncate(used);
                if sender.send(Ok(buffer)).is_err() || eof {
                    break;
                }
            }
        });

        let stderr_worker = thread::spawn(move || {
            let mut stderr = stderr;
            let mut tail = Vec::with_capacity(STDERR_TAIL_LIMIT);
            let mut buffer = [0u8; 1024];
            loop {
                match stderr.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(read) => {
                        tail.extend_from_slice(&buffer[..read]);
                        if tail.len() > STDERR_TAIL_LIMIT {
                            let excess = tail.len() - STDERR_TAIL_LIMIT;
                            tail.drain(..excess);
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            tail
        });

        Ok(Self {
            child: Some(child),
            receiver: Some(receiver),
            stdout_worker: Some(stdout_worker),
            stderr_worker: Some(stderr_worker),
            cancel,
            pending: None,
            next_index: 0,
            file_id,
            finished: false,
        })
    }

    /// One-chunk lookahead is required to mark the final chunk and set its count.
    pub fn next_chunk(&mut self) -> Result<Option<AudioChunk>> {
        if self.finished {
            return Ok(None);
        }

        let current = match self.pending.take() {
            Some(chunk) => Some(chunk),
            None => match self.receive_chunk() {
                Ok(chunk) => chunk,
                Err(error) => {
                    self.abort();
                    return Err(error);
                }
            },
        };

        let Some(current) = current else {
            self.finish()?;
            if self.next_index == 0 {
                bail!("yt-dlp produced an empty audio stream");
            }
            return Ok(None);
        };

        let next = match self.receive_chunk() {
            Ok(chunk) => chunk,
            Err(error) => {
                self.abort();
                return Err(error);
            }
        };
        let is_last = next.is_none();
        if let Some(next) = next {
            self.pending = Some(next);
        }
        if is_last {
            self.finish()?;
        }

        let index = self.next_index;
        self.next_index += 1;
        Ok(Some(AudioChunk {
            index,
            total_chunks: is_last.then_some(index + 1),
            is_last,
            file_id: self.file_id.clone(),
            bytes: current,
        }))
    }

    fn receive_chunk(&mut self) -> Result<Option<Vec<u8>>> {
        loop {
            if self.cancel.load(Ordering::SeqCst) {
                self.abort();
                bail!("cancelled");
            }
            let received = self
                .receiver
                .as_ref()
                .context("audio stream receiver is closed")?
                .recv_timeout(RECEIVE_POLL);
            match received {
                Ok(Ok(bytes)) => return Ok(Some(bytes)),
                Ok(Err(error)) => return Err(error).context("failed reading yt-dlp audio stdout"),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
            }
        }
    }

    fn finish(&mut self) -> Result<()> {
        if self.finished {
            return Ok(());
        }
        let started = Instant::now();
        let status = loop {
            if self.cancel.load(Ordering::SeqCst) {
                self.abort();
                bail!("cancelled");
            }
            let child = self
                .child
                .as_mut()
                .context("yt-dlp process is unavailable")?;
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if started.elapsed() >= PROCESS_EXIT_GRACE {
                self.abort();
                bail!("yt-dlp did not exit after closing audio stdout");
            }
            thread::sleep(Duration::from_millis(25));
        };

        self.finished = true;
        self.receiver.take();
        if let Some(worker) = self.stdout_worker.take() {
            worker
                .join()
                .map_err(|_| anyhow!("yt-dlp stdout reader panicked"))?;
        }
        let stderr = self
            .stderr_worker
            .take()
            .and_then(|worker| worker.join().ok())
            .unwrap_or_default();

        if !status.success() {
            let category = classify_yt_dlp_failure(&stderr);
            bail!(
                "yt-dlp exited with status code {:?}: {category}",
                status.code()
            );
        }
        Ok(())
    }

    fn abort(&mut self) {
        self.receiver.take();
        if let Some(child) = self.child.as_mut() {
            if child.try_wait().ok().flatten().is_none() {
                #[cfg(windows)]
                {
                    let pid = child.id().to_string();
                    let _ = Command::new("taskkill")
                        .args(["/PID", &pid, "/T", "/F"])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
                let _ = child.kill();
            }
            let _ = child.wait();
        }
        if let Some(worker) = self.stdout_worker.take() {
            let _ = worker.join();
        }
        if let Some(worker) = self.stderr_worker.take() {
            let _ = worker.join();
        }
        self.finished = true;
    }
}

impl Drop for YtDlpAudioStream<'_> {
    fn drop(&mut self) {
        if !self.finished {
            self.abort();
        }
    }
}

/// Convert downloader stderr into a small, non-sensitive diagnostic category.
/// Raw lines may contain video URLs, proxy URLs or credentials and are never
/// included in returned errors or logs.
fn classify_yt_dlp_failure(stderr: &[u8]) -> &'static str {
    let message = String::from_utf8_lossy(stderr).to_ascii_lowercase();
    if message.contains("sign in to confirm")
        || message.contains("confirm you're not a bot")
        || message.contains("confirm you are not a bot")
        || message.contains("not a bot")
    {
        "YouTube requested sign-in or bot verification"
    } else if message.contains("http error 403") || message.contains("403 forbidden") {
        "YouTube denied the request (HTTP 403)"
    } else if message.contains("requested format is not available")
        || message.contains("no suitable formats")
    {
        "the requested audio format is unavailable"
    } else if message.contains("private video")
        || message.contains("video unavailable")
        || message.contains("video is unavailable")
    {
        "the video is private or unavailable"
    } else if message.contains("timed out")
        || message.contains("connection reset")
        || message.contains("name or service not known")
        || message.contains("temporary failure in name resolution")
        || message.contains("unable to download webpage")
    {
        "network, DNS or proxy request failed"
    } else {
        "yt-dlp reported an error; raw diagnostics were suppressed"
    }
}

/// A source that yields bounded, ordered audio chunks.
pub trait AudioChunkSource {
    fn next_audio_chunk(&mut self) -> Result<Option<AudioChunk>>;
}

impl AudioChunkSource for YtDlpAudioStream<'_> {
    fn next_audio_chunk(&mut self) -> Result<Option<AudioChunk>> {
        self.next_chunk()
    }
}

/// The upload sink owns the protocol-specific request encoding and transport.
pub trait AudioChunkSink {
    fn upload_audio_chunk(
        &mut self,
        video_url: &str,
        translation_id: &str,
        chunk: &AudioChunk,
    ) -> Result<()>;
}

/// Streams one chunk at a time and retries a failed upload before reading the next.
/// The source's one-chunk lookahead keeps memory bounded and marks only the last
/// protobuf request with the final chunk count.
pub fn upload_audio_stream<S, T>(
    source: &mut S,
    sink: &mut T,
    video_url: &str,
    translation_id: &str,
    cancel: &AtomicBool,
    max_attempts: usize,
    retry_delay: Duration,
) -> Result<usize>
where
    S: AudioChunkSource,
    T: AudioChunkSink,
{
    upload_audio_stream_with_callback(
        source,
        sink,
        video_url,
        translation_id,
        cancel,
        max_attempts,
        retry_delay,
        |_| Ok(()),
    )
}

/// Uploads each bounded chunk serially and notifies the state machine only after
/// the sink accepted that chunk. The callback never sees an unacknowledged chunk.
pub fn upload_audio_stream_with_callback<S, T, F>(
    source: &mut S,
    sink: &mut T,
    video_url: &str,
    translation_id: &str,
    cancel: &AtomicBool,
    max_attempts: usize,
    retry_delay: Duration,
    mut on_uploaded: F,
) -> Result<usize>
where
    S: AudioChunkSource,
    T: AudioChunkSink,
    F: FnMut(&AudioChunk) -> Result<()>,
{
    if max_attempts == 0 {
        bail!("VOT upload requires at least one attempt");
    }

    let mut uploaded = 0usize;
    loop {
        if cancel.load(Ordering::SeqCst) {
            bail!("cancelled");
        }
        let Some(chunk) = source.next_audio_chunk()? else {
            if cancel.load(Ordering::SeqCst) {
                bail!("cancelled");
            }
            return Ok(uploaded);
        };

        let mut success = false;
        for attempt in 1..=max_attempts {
            if cancel.load(Ordering::SeqCst) {
                bail!("cancelled");
            }
            if sink
                .upload_audio_chunk(video_url, translation_id, &chunk)
                .is_ok()
            {
                success = true;
                break;
            }
            if attempt < max_attempts {
                let deadline = Instant::now() + retry_delay;
                while Instant::now() < deadline {
                    if cancel.load(Ordering::SeqCst) {
                        bail!("cancelled");
                    }
                    thread::sleep(
                        RECEIVE_POLL.min(deadline.saturating_duration_since(Instant::now())),
                    );
                }
            }
        }
        if !success {
            bail!(
                "VOT audio upload failed for chunk {} after {} attempts",
                chunk.index,
                max_attempts
            );
        }

        on_uploaded(&chunk)?;
        uploaded += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::VecDeque, sync::atomic::AtomicBool};

    struct MemorySource(VecDeque<AudioChunk>);
    impl AudioChunkSource for MemorySource {
        fn next_audio_chunk(&mut self) -> Result<Option<AudioChunk>> {
            Ok(self.0.pop_front())
        }
    }

    #[derive(Default)]
    struct RecordingSink {
        failures_left: usize,
        attempts: Vec<usize>,
        uploaded: Vec<(usize, Option<usize>, bool, usize)>,
    }
    impl AudioChunkSink for RecordingSink {
        fn upload_audio_chunk(
            &mut self,
            _video_url: &str,
            _translation_id: &str,
            chunk: &AudioChunk,
        ) -> Result<()> {
            if self.attempts.len() <= chunk.index {
                self.attempts.resize(chunk.index + 1, 0);
            }
            self.attempts[chunk.index] += 1;
            if self.failures_left > 0 {
                self.failures_left -= 1;
                bail!("fixture upload failure");
            }
            self.uploaded.push((
                chunk.index,
                chunk.total_chunks,
                chunk.is_last,
                chunk.bytes.len(),
            ));
            Ok(())
        }
    }

    fn memory_chunk(index: usize, total: Option<usize>, is_last: bool) -> AudioChunk {
        AudioChunk {
            index,
            total_chunks: total,
            is_last,
            file_id: "fixture-file".into(),
            bytes: vec![index as u8 + 1; 3],
        }
    }

    #[test]
    fn upload_pipeline_retries_serially_and_preserves_last_chunk_metadata() {
        let mut source = MemorySource(VecDeque::from([
            memory_chunk(0, None, false),
            memory_chunk(1, Some(2), true),
        ]));
        let mut sink = RecordingSink {
            failures_left: 2,
            ..Default::default()
        };
        let cancel = AtomicBool::new(false);

        let uploaded = upload_audio_stream(
            &mut source,
            &mut sink,
            "https://example.invalid/video",
            "translation-fixture",
            &cancel,
            3,
            Duration::ZERO,
        )
        .unwrap();

        assert_eq!(uploaded, 2);
        assert_eq!(sink.attempts, vec![3, 1]);
        assert_eq!(
            sink.uploaded,
            vec![(0, None, false, 3), (1, Some(2), true, 3)]
        );
    }

    #[test]
    fn upload_pipeline_stops_before_reading_when_cancelled() {
        let mut source = MemorySource(VecDeque::from([memory_chunk(0, Some(1), true)]));
        let mut sink = RecordingSink::default();
        let cancel = AtomicBool::new(true);
        let error = upload_audio_stream(
            &mut source,
            &mut sink,
            "https://example.invalid/video",
            "translation-fixture",
            &cancel,
            3,
            Duration::ZERO,
        )
        .unwrap_err();
        assert!(error.to_string().contains("cancelled"));
        assert!(sink.uploaded.is_empty());
    }

    #[test]
    fn yt_dlp_failure_classifier_never_returns_raw_diagnostics() {
        let stderr = b"ERROR: Sign in to confirm you are not a bot at https://user:password@proxy.invalid/?token=secret";
        let category = classify_yt_dlp_failure(stderr);
        assert_eq!(category, "YouTube requested sign-in or bot verification");
        assert!(!category.contains("proxy.invalid"));
        assert!(!category.contains("password"));
        assert!(!category.contains("secret"));
        assert_eq!(
            classify_yt_dlp_failure(b"ERROR: HTTP Error 403: Forbidden"),
            "YouTube denied the request (HTTP 403)"
        );
        assert_eq!(
            classify_yt_dlp_failure(b"ERROR: Requested format is not available"),
            "the requested audio format is unavailable"
        );
        assert_eq!(
            classify_yt_dlp_failure(b"ERROR: unknown"),
            "yt-dlp reported an error; raw diagnostics were suppressed"
        );
    }

    #[cfg(windows)]
    fn powershell_writer(bytes: &[u8]) -> Command {
        let values = bytes
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let script =
            format!("$b=[byte[]]({values});[Console]::OpenStandardOutput().Write($b,0,$b.Length)");
        let mut command = Command::new("powershell.exe");
        command.args(["-NoProfile", "-Command", &script]);
        command
    }

    #[cfg(windows)]
    #[test]
    fn streams_binary_stdout_in_bounded_chunks_and_marks_only_the_last() {
        let cancel = AtomicBool::new(false);
        let command = powershell_writer(&[1, 2, 3, 4, 5, 6, 7, 8, 9]);
        let mut stream =
            YtDlpAudioStream::from_command(command, 4, "fixture-file".into(), &cancel).unwrap();
        let first = stream.next_chunk().unwrap().unwrap();
        assert_eq!(first.bytes, [1, 2, 3, 4]);
        assert_eq!(first.index, 0);
        assert_eq!(first.total_chunks, None);
        assert!(!first.is_last);
        let second = stream.next_chunk().unwrap().unwrap();
        assert_eq!(second.bytes, [5, 6, 7, 8]);
        assert_eq!(second.index, 1);
        assert_eq!(second.total_chunks, None);
        assert!(!second.is_last);
        let last = stream.next_chunk().unwrap().unwrap();
        assert_eq!(last.bytes, [9]);
        assert_eq!(last.index, 2);
        assert_eq!(last.total_chunks, Some(3));
        assert!(last.is_last);
        assert!(stream.next_chunk().unwrap().is_none());
    }

    #[cfg(windows)]
    #[test]
    fn exact_multiple_marks_the_previous_full_chunk_as_last() {
        let cancel = AtomicBool::new(false);
        let command = powershell_writer(&[1, 2, 3, 4, 5, 6, 7, 8]);
        let mut stream =
            YtDlpAudioStream::from_command(command, 4, "fixture-file".into(), &cancel).unwrap();
        assert!(!stream.next_chunk().unwrap().unwrap().is_last);
        let last = stream.next_chunk().unwrap().unwrap();
        assert!(last.is_last);
        assert_eq!(last.total_chunks, Some(2));
        assert_eq!(last.bytes, [5, 6, 7, 8]);
        assert!(stream.next_chunk().unwrap().is_none());
    }

    #[cfg(windows)]
    #[test]
    fn empty_stream_fails_without_emitting_zero_length_chunk() {
        let cancel = AtomicBool::new(false);
        let mut command = Command::new("cmd.exe");
        command.args(["/C", "exit 0"]);
        let mut stream =
            YtDlpAudioStream::from_command(command, 4, "fixture-file".into(), &cancel).unwrap();
        assert!(
            stream
                .next_chunk()
                .unwrap_err()
                .to_string()
                .contains("empty audio stream")
        );
    }

    /// Manual smoke test: set STREAMTUBE_VOT_AUDIO_SMOKE_URL to a public
    /// YouTube URL. It reads the audio locally through the app-configured
    /// downloader/proxy/IP-family settings and never uploads it.
    #[cfg(windows)]
    #[test]
    #[ignore = "manual local yt-dlp/network smoke test; no provider upload"]
    fn app_settings_ytdlp_streams_public_audio_without_upload() {
        let url = std::env::var("STREAMTUBE_VOT_AUDIO_SMOKE_URL")
            .expect("set STREAMTUBE_VOT_AUDIO_SMOKE_URL to a public YouTube URL");
        let cancel = AtomicBool::new(false);
        let mut stream = YtDlpAudioStream::spawn_from_app_settings(
            &url,
            None,
            "local-audio-smoke".into(),
            &cancel,
        )
        .unwrap();

        let mut index = 0usize;
        let mut total_bytes = 0usize;
        while let Some(chunk) = stream.next_chunk().unwrap() {
            assert_eq!(chunk.index, index);
            assert!(!chunk.bytes.is_empty());
            if chunk.is_last {
                assert_eq!(chunk.total_chunks, Some(index + 1));
            } else {
                assert_eq!(chunk.total_chunks, None);
            }
            total_bytes += chunk.bytes.len();
            index += 1;
        }
        assert!(total_bytes > 0, "yt-dlp returned no audio bytes");
        assert!(index > 0, "yt-dlp returned no audio chunks");
        eprintln!("yt-dlp local smoke test: {index} chunks, {total_bytes} bytes; no upload");
    }

    #[cfg(windows)]
    #[test]
    fn cancellation_kills_the_child_process_and_returns() {
        let cancel = AtomicBool::new(true);
        let mut command = Command::new("powershell.exe");
        command.args(["-NoProfile", "-Command", "Start-Sleep -Seconds 30"]);
        let mut stream =
            YtDlpAudioStream::from_command(command, 4, "fixture-file".into(), &cancel).unwrap();
        assert!(
            stream
                .next_chunk()
                .unwrap_err()
                .to_string()
                .contains("cancelled")
        );
    }
}
