use std::future::Future;
use std::pin::Pin;
use std::process::Stdio;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Deserialize;
use tokio::io::AsyncReadExt;
use ultratube_core::models::validate_video_id;

use crate::source::{
    CancelRx, MediaSource, ResolveError, ResolveFailureKind, ResolvedSource, SourceResolver,
};

const RESOLVE_TIMEOUT: Duration = Duration::from_secs(20);
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_STDOUT_BYTES: usize = 8 * 1024 * 1024;
const MAX_STDERR_BYTES: usize = 64 * 1024;
const FORMAT_SELECTOR: &str = "bv*[vcodec^=avc1][height<=2160]+ba/bv*[vcodec^=h264][height<=2160]+ba/bv*[vcodec^=vp9][height<=2160]+ba/bv*[height<=2160]+ba/bv*+ba/b";
const FORMAT_SELECTOR_AUDIO: &str = "bestaudio/best";

#[derive(Debug, Clone, PartialEq, Eq)]
enum ProbeState {
    Unknown,
    Available(String),
    Missing,
}

pub struct YtDlpResolver {
    enabled: AtomicBool,
    probe: RwLock<ProbeState>,
    program: String,
}

impl Default for YtDlpResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl YtDlpResolver {
    pub fn new() -> Self {
        let program = std::env::var("ULTRATUBE_YTDLP_BIN")
            .ok()
            .filter(|p| {
                !p.trim().is_empty() && !p.chars().any(|c| c.is_whitespace() || c.is_control())
            })
            .unwrap_or_else(|| "yt-dlp".to_string());
        Self {
            enabled: AtomicBool::new(true),
            probe: RwLock::new(ProbeState::Unknown),
            program,
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn program(&self) -> &str {
        &self.program
    }

    pub async fn available(&self) -> std::result::Result<String, ResolveError> {
        if let cached @ (ProbeState::Available(_) | ProbeState::Missing) =
            self.probe.read().expect("probe lock").clone()
        {
            return match cached {
                ProbeState::Available(version) => Ok(version),
                ProbeState::Missing => Err(missing_error(&self.program)),
                ProbeState::Unknown => unreachable!("probe states above are exhaustive"),
            };
        }
        let (keep_open, rx) = tokio::sync::oneshot::channel::<()>();
        let result = self.run(&["--version"], PROBE_TIMEOUT, rx).await;
        drop(keep_open);
        let state = match result {
            Ok((stdout, _)) => {
                let version = String::from_utf8_lossy(&stdout).trim().to_string();
                if version.is_empty() {
                    ProbeState::Missing
                } else {
                    ProbeState::Available(version)
                }
            }
            Err(_) => ProbeState::Missing,
        };
        *self.probe.write().expect("probe lock") = state.clone();
        match state {
            ProbeState::Available(version) => Ok(version),
            _ => Err(missing_error(&self.program)),
        }
    }

    fn watch_url(video_id: &str) -> std::result::Result<String, ResolveError> {
        if !validate_video_id(video_id) {
            return Err(ResolveError::InvalidInput(format!(
                "invalid video id: {video_id:?}"
            )));
        }
        Ok(format!("https://www.youtube.com/watch?v={video_id}"))
    }

    async fn run(
        &self,
        args: &[&str],
        timeout: Duration,
        cancel: CancelRx,
    ) -> std::result::Result<(Vec<u8>, Vec<u8>), ResolveError> {
        let mut command = tokio::process::Command::new(&self.program);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = command.spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                ResolveError::Unavailable(format!("{} not found", self.program))
            } else {
                ResolveError::Failed {
                    kind: ResolveFailureKind::Unknown,
                    message: format!("spawn {}: {e}", self.program),
                }
            }
        })?;
        let stdout = child.stdout.take().expect("stdout piped");
        let stderr = child.stderr.take().expect("stderr piped");
        let out_task = tokio::spawn(read_bounded(stdout, MAX_STDOUT_BYTES));
        let err_task = tokio::spawn(read_bounded(stderr, MAX_STDERR_BYTES));
        let finish = async {
            let (status, out, err) = tokio::join!(child.wait(), out_task, err_task);
            (status, out, err)
        };
        tokio::pin!(finish);
        tokio::select! {
            _ = cancel => Err(ResolveError::Cancelled),
            result = tokio::time::timeout(timeout, &mut finish) => match result {
                Err(_) => Err(ResolveError::Timeout),
                Ok((status, out, err)) => {
                    let status = status.map_err(|e| ResolveError::Failed {
                        kind: ResolveFailureKind::Unknown,
                        message: format!("{} failed: {e}", self.program),
                    })?;
                    let out = out.unwrap_or_else(|e| Err(std::io::Error::other(e.to_string())));
                    let err = err.unwrap_or_else(|e| Err(std::io::Error::other(e.to_string())));
                    if !status.success() {
                        let stderr_text = err
                            .map(|bytes| String::from_utf8_lossy(&bytes).to_string())
                            .unwrap_or_default();
                        return Err(classify_failure(status.code(), &stderr_text));
                    }
                    let out = out.map_err(|e| ResolveError::Failed {
                        kind: ResolveFailureKind::Parse,
                        message: format!("bounded read failed: {e}"),
                    })?;
                    let err = err.unwrap_or_default();
                    Ok((out, err))
                }
            },
        }
    }
}

fn missing_error(program: &str) -> ResolveError {
    ResolveError::Unavailable(format!(
        "{program} was not found; install yt-dlp to enable YouTube playback"
    ))
}

impl SourceResolver for YtDlpResolver {
    fn name(&self) -> &'static str {
        "yt-dlp"
    }

    fn supports(&self, source: &MediaSource) -> bool {
        matches!(source, MediaSource::YouTubeVideoId(_))
    }

    fn resolve(
        &self,
        source: MediaSource,
        cancel: CancelRx,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<ResolvedSource, ResolveError>> + Send + '_>>
    {
        Box::pin(self.resolve_inner(source, FORMAT_SELECTOR, cancel))
    }
}

impl YtDlpResolver {
    /// Resolve an audio-only stream (Music Mode). Same non-official resolver,
    /// same disclosure; only the requested format differs.
    pub async fn resolve_audio(
        &self,
        source: MediaSource,
        cancel: CancelRx,
    ) -> std::result::Result<ResolvedSource, ResolveError> {
        self.resolve_inner(source, FORMAT_SELECTOR_AUDIO, cancel)
            .await
    }

    async fn resolve_inner(
        &self,
        source: MediaSource,
        format: &str,
        cancel: CancelRx,
    ) -> std::result::Result<ResolvedSource, ResolveError> {
        let MediaSource::YouTubeVideoId(video_id) = source else {
            return Err(ResolveError::Unsupported(
                "yt-dlp resolver handles youtube ids only",
            ));
        };
        let watch_url = Self::watch_url(&video_id)?;
        if !self.enabled() {
            return Err(ResolveError::Unavailable(
                "YouTube resolution is disabled in Settings".into(),
            ));
        }
        self.available().await?;
        let (stdout, _stderr) = match self
            .run(
                &[
                    "--no-playlist",
                    "--no-warnings",
                    "--no-progress",
                    "-f",
                    format,
                    "-J",
                    &watch_url,
                ],
                RESOLVE_TIMEOUT,
                cancel,
            )
            .await
        {
            Ok(result) => result,
            Err(e) => {
                tracing::info!(resolver = "yt-dlp", video_id, error = %e, "resolve failed");
                return Err(e);
            }
        };
        parse_info(&stdout)
    }
}

fn classify_failure(code: Option<i32>, stderr: &str) -> ResolveError {
    let needle = stderr.to_lowercase();
    let kind = if needle.contains("private video") {
        ResolveFailureKind::Private
    } else if needle.contains("age") || needle.contains("sign in to confirm") {
        ResolveFailureKind::AgeRestricted
    } else if needle.contains("drm") {
        ResolveFailureKind::DrmProtected
    } else if needle.contains("available in your country") || needle.contains("geo") {
        ResolveFailureKind::GeoBlocked
    } else if needle.contains("video unavailable") {
        ResolveFailureKind::Unavailable
    } else {
        ResolveFailureKind::Unknown
    };
    let message = stderr
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("yt-dlp exited with an error")
        .chars()
        .take(200)
        .collect::<String>();
    ResolveError::Failed {
        kind,
        message: format!("exit code {code:?}: {message}"),
    }
}

async fn read_bounded<R: tokio::io::AsyncRead + Unpin + Send + 'static>(
    mut reader: R,
    max: usize,
) -> std::io::Result<Vec<u8>> {
    let mut buf = Vec::with_capacity(64 * 1024);
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut chunk).await?;
        if n == 0 {
            return Ok(buf);
        }
        if buf.len() + n > max {
            return Err(std::io::Error::new(
                std::io::ErrorKind::FileTooLarge,
                "resolver output exceeded the bounded limit",
            ));
        }
        buf.extend_from_slice(&chunk[..n]);
    }
}

#[derive(Deserialize)]
struct YtDlpInfo {
    #[serde(default)]
    url: Option<String>,
    #[serde(rename = "requested_formats", default)]
    requested_formats: Vec<YtDlpFormat>,
}

#[derive(Deserialize)]
struct YtDlpFormat {
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    vcodec: Option<String>,
    #[serde(default)]
    acodec: Option<String>,
}

fn parse_info(stdout: &[u8]) -> std::result::Result<ResolvedSource, ResolveError> {
    let info: YtDlpInfo = serde_json::from_slice(stdout).map_err(|e| ResolveError::Failed {
        kind: ResolveFailureKind::Parse,
        message: e.to_string(),
    })?;
    let mut source = ResolvedSource::default();
    if info.requested_formats.is_empty() {
        source.video_url = info.url.ok_or(ResolveError::Failed {
            kind: ResolveFailureKind::Parse,
            message: "no playable url in resolver output".into(),
        })?;
        return Ok(source);
    }
    let mut audio: Option<String> = None;
    for format in &info.requested_formats {
        let Some(url) = &format.url else { continue };
        let video_track = format
            .vcodec
            .as_deref()
            .map(|v| v != "none")
            .unwrap_or(false);
        let audio_track = format
            .acodec
            .as_deref()
            .map(|a| a != "none")
            .unwrap_or(false);
        if video_track && source.video_url.is_empty() {
            source.video_url = url.clone();
        } else if audio_track && !video_track {
            audio = Some(url.clone());
        }
    }
    if source.video_url.is_empty() {
        source.video_url = audio.clone().unwrap_or_default();
        audio = None;
    }
    if source.video_url.is_empty() {
        return Err(ResolveError::Failed {
            kind: ResolveFailureKind::Parse,
            message: "no playable url in resolver output".into(),
        });
    }
    source.audio_url = audio;
    Ok(source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watch_url_validates_ids() {
        assert!(
            YtDlpResolver::watch_url("dQw4w9WgXcQ")
                .expect("valid")
                .ends_with("watch?v=dQw4w9WgXcQ")
        );
        assert!(YtDlpResolver::watch_url("../etc/passwd").is_err());
        assert!(YtDlpResolver::watch_url("").is_err());
    }

    #[test]
    fn parses_progressive_single_format() {
        let json = br#"{"_type":"video","id":"abc","url":"https://media.example.com/prog.mp4","is_live":false}"#;
        let resolved = parse_info(json).expect("parse");
        assert_eq!(resolved.video_url, "https://media.example.com/prog.mp4");
        assert!(resolved.audio_url.is_none());
    }

    #[test]
    fn parses_separate_video_and_audio() {
        let json = br#"{
            "_type":"video",
            "requested_formats":[
                {"url":"https://media.example.com/video.m3u8","vcodec":"avc1","acodec":"none"},
                {"url":"https://media.example.com/audio.m3u8","vcodec":"none","acodec":"mp4a"}
            ]
        }"#;
        let resolved = parse_info(json).expect("parse");
        assert_eq!(resolved.video_url, "https://media.example.com/video.m3u8");
        assert_eq!(
            resolved.audio_url.as_deref(),
            Some("https://media.example.com/audio.m3u8")
        );
    }

    #[test]
    fn parse_failure_when_no_url() {
        let err = parse_info(br#"{"_type":"video"}"#).expect_err("err");
        assert!(matches!(
            err,
            ResolveError::Failed {
                kind: ResolveFailureKind::Parse,
                ..
            }
        ));
    }

    #[test]
    fn classifies_failures_from_stderr() {
        match classify_failure(
            Some(1),
            "ERROR: [youtube] abc: Private video. Sign in if you have been granted access",
        ) {
            ResolveError::Failed { kind, .. } => assert_eq!(kind, ResolveFailureKind::Private),
            other => panic!("unexpected {other:?}"),
        }
        match classify_failure(Some(1), "ERROR: [youtube] abc: Video unavailable") {
            ResolveError::Failed { kind, .. } => assert_eq!(kind, ResolveFailureKind::Unavailable),
            other => panic!("unexpected {other:?}"),
        }
        match classify_failure(Some(1), "ERROR: Unsupported DRM protection scheme") {
            ResolveError::Failed { kind, .. } => assert_eq!(kind, ResolveFailureKind::DrmProtected),
            other => panic!("unexpected {other:?}"),
        }
        match classify_failure(
            Some(1),
            "ERROR: [youtube] abc: The uploader has not made this video available in your country",
        ) {
            ResolveError::Failed { kind, .. } => assert_eq!(kind, ResolveFailureKind::GeoBlocked),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn resolver_defaults() {
        unsafe { std::env::remove_var("ULTRATUBE_YTDLP_BIN") };
        let resolver = YtDlpResolver::new();
        assert_eq!(resolver.name(), "yt-dlp");
        assert_eq!(resolver.program(), "yt-dlp");
        assert!(resolver.enabled());
        assert!(resolver.supports(&MediaSource::YouTubeVideoId("dQw4w9WgXcQ".into())));
        assert!(!resolver.supports(&MediaSource::LocalFile("/tmp/x.mp4".into())));
        resolver.set_enabled(false);
        assert!(!resolver.enabled());
    }

    #[test]
    fn format_selector_prefers_hardware_decodable_codecs() {
        assert!(
            FORMAT_SELECTOR.starts_with("bv*[vcodec^=avc1]"),
            "H.264 must be preferred first"
        );
        assert!(
            FORMAT_SELECTOR.contains("bv*[vcodec^=vp9]"),
            "VP9 must be the second choice"
        );
        assert!(
            FORMAT_SELECTOR.contains("height<=2160"),
            "4K streams must stay selectable"
        );
        assert!(
            FORMAT_SELECTOR.ends_with("bv*+ba/b"),
            "a final catch-all must remain for odd sources"
        );
    }

    #[test]
    fn audio_format_selector_is_audio_only() {
        assert!(FORMAT_SELECTOR_AUDIO.starts_with("bestaudio"));
        assert!(!FORMAT_SELECTOR_AUDIO.contains("bv*"));
    }

    #[test]
    fn read_bounded_stops_at_limit() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        rt.block_on(async {
            let reader: &[u8] = &[0u8; 128 * 1024][..];
            let err = read_bounded(reader, 1024).await.expect_err("err");
            assert_eq!(err.kind(), std::io::ErrorKind::FileTooLarge);
        });
    }

    #[test]
    fn missing_probe_returns_typed_error() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        rt.block_on(async {
            let mut resolver = YtDlpResolver::new();
            resolver.probe = RwLock::new(ProbeState::Missing);
            let err = resolver.available().await.expect_err("err");
            assert!(matches!(err, ResolveError::Unavailable(_)));
        });
    }
}
