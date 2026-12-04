use std::path::PathBuf;

use ultratube_core::{Error, Result};

#[derive(Debug, Clone, PartialEq)]
pub enum PlaybackState {
    Stopped,
    Playing,
    Paused,
    Buffering,
    Ended,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaybackSource {
    YouTube { video_id: String },
    LocalFile { path: PathBuf },
    DirectStream { url: String },
}

impl PlaybackSource {
    pub fn youtube(video_id: &str) -> Result<Self> {
        if !ultratube_core::models::validate_video_id(video_id) {
            return Err(Error::InvalidInput(format!("invalid video id: {video_id:?}")));
        }
        Ok(Self::YouTube { video_id: video_id.to_string() })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlaybackCommand {
    Play,
    Pause,
    SeekSeconds(f64),
    SetVolume(f64),
    Stop,
}

pub trait PlaybackEngine {
    fn load(&mut self, source: &PlaybackSource) -> Result<()>;
    fn command(&mut self, command: &PlaybackCommand) -> Result<()>;
    fn shutdown(&mut self);
}

pub fn validate_command_volume(volume: f64) -> Result<()> {
    if !(0.0..=1.0).contains(&volume) {
        return Err(Error::InvalidInput(format!("volume out of range: {volume}")));
    }
    Ok(())
}

pub fn validate_seek_target(position: f64, duration: f64) -> Result<()> {
    if !position.is_finite() || position < 0.0 {
        return Err(Error::InvalidInput(format!("invalid seek target: {position}")));
    }
    if duration > 0.0 && position > duration {
        return Err(Error::InvalidInput(format!("seek beyond duration: {position} > {duration}")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_validates_video_ids() {
        assert!(PlaybackSource::youtube("dQw4w9WgXcQ").is_ok());
        assert!(PlaybackSource::youtube("../etc/passwd").is_err());
        assert!(PlaybackSource::youtube("").is_err());
    }

    #[test]
    fn volume_and_seek_validation() {
        assert!(validate_command_volume(0.0).is_ok());
        assert!(validate_command_volume(1.0).is_ok());
        assert!(validate_command_volume(1.5).is_err());
        assert!(validate_command_volume(-0.1).is_err());
        assert!(validate_seek_target(10.0, 0.0).is_ok());
        assert!(validate_seek_target(10.0, 100.0).is_ok());
        assert!(validate_seek_target(101.0, 100.0).is_err());
        assert!(validate_seek_target(-1.0, 100.0).is_err());
        assert!(validate_seek_target(f64::NAN, 100.0).is_err());
    }
}
