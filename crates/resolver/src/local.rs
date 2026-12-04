use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;

use crate::source::{
    AuthorizedUrlRules, CancelRx, MediaSource, ResolveError, ResolveFailureKind, ResolvedSource,
    SourceResolver,
};

pub struct LocalResolver;

impl SourceResolver for LocalResolver {
    fn name(&self) -> &'static str {
        "local"
    }

    fn supports(&self, source: &MediaSource) -> bool {
        matches!(
            source,
            MediaSource::LocalFile(_) | MediaSource::AuthorizedUrl(_)
        )
    }

    fn resolve(
        &self,
        source: MediaSource,
        _cancel: CancelRx,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<ResolvedSource, ResolveError>> + Send + '_>>
    {
        Box::pin(async move {
            match source {
                MediaSource::LocalFile(path) => {
                    let path: PathBuf = path;
                    let metadata =
                        tokio::fs::metadata(&path)
                            .await
                            .map_err(|e| ResolveError::Failed {
                                kind: ResolveFailureKind::Unavailable,
                                message: format!("local file: {e}"),
                            })?;
                    if !metadata.is_file() {
                        return Err(ResolveError::Failed {
                            kind: ResolveFailureKind::Unavailable,
                            message: "path is not a regular file".into(),
                        });
                    }
                    Ok(ResolvedSource::direct(path.to_string_lossy().to_string()))
                }
                MediaSource::AuthorizedUrl(url) => {
                    AuthorizedUrlRules::validate(&url)?;
                    Ok(ResolvedSource::direct(url))
                }
                MediaSource::YouTubeVideoId(_) => Err(ResolveError::Unsupported(
                    "local resolver does not handle youtube ids",
                )),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(source: MediaSource) -> std::result::Result<ResolvedSource, ResolveError> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let _ = tx.send(());
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        rt.block_on(LocalResolver.resolve(source, rx))
    }

    #[test]
    fn resolves_existing_local_file() {
        let dir = std::env::temp_dir().join(format!("ultratube-local-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sample.mp4");
        std::fs::write(&file, b"x").unwrap();
        let resolved = resolve(MediaSource::LocalFile(file)).expect("resolve");
        assert!(!resolved.video_url.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn missing_file_is_typed_failure() {
        let err = resolve(MediaSource::LocalFile("/nonexistent/nope.mp4".into()))
            .err()
            .expect("err");
        assert!(matches!(
            err,
            ResolveError::Failed {
                kind: ResolveFailureKind::Unavailable,
                ..
            }
        ));
    }

    #[test]
    fn directories_rejected() {
        let err = resolve(MediaSource::LocalFile("/tmp".into()))
            .err()
            .expect("err");
        assert!(matches!(
            err,
            ResolveError::Failed {
                kind: ResolveFailureKind::Unavailable,
                ..
            }
        ));
    }

    #[test]
    fn rejects_youtube_ids() {
        assert!(matches!(
            resolve(MediaSource::YouTubeVideoId("dQw4w9WgXcQ".into())),
            Err(ResolveError::Unsupported(_))
        ));
    }

    #[test]
    fn supports_only_local_sources() {
        assert!(LocalResolver.supports(&MediaSource::LocalFile("/tmp/a.mp4".into())));
        assert!(LocalResolver.supports(&MediaSource::AuthorizedUrl(
            "https://example.com/a.m3u8".into()
        )));
        assert!(!LocalResolver.supports(&MediaSource::YouTubeVideoId("dQw4w9WgXcQ".into())));
    }
}
