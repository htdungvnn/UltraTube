use ultratube_core::Result;

#[derive(Debug, Clone, PartialEq)]
pub enum PlaybackState {
    Idle,
    Resolving,
    Buffering,
    Playing,
    Paused,
    Ended,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlayerCommand {
    Play,
    Pause,
    SeekSeconds(f64),
    SetVolume(f32),
    Stop,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlayerEvent {
    StateChanged(PlaybackState),
    PositionChanged(f64),
    DurationChanged(f64),
    DecodeChanged(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerEngineStatus {
    Idle,
    Active,
}

pub fn validate_command_volume(volume: f32) -> Result<()> {
    if !(0.0..=1.0).contains(&volume) {
        return Err(ultratube_core::Error::InvalidInput(format!(
            "volume out of range: {volume}"
        )));
    }
    Ok(())
}

pub fn validate_seek_target(position: f64, duration: f64) -> Result<()> {
    if !position.is_finite() || position < 0.0 {
        return Err(ultratube_core::Error::InvalidInput(format!(
            "invalid seek target: {position}"
        )));
    }
    if duration > 0.0 && position > duration {
        return Err(ultratube_core::Error::InvalidInput(format!(
            "seek beyond duration: {position} > {duration}"
        )));
    }
    Ok(())
}

pub fn decode_label(hwdec_current: &str) -> String {
    match hwdec_current {
        "" | "no" => "software (CPU)".to_string(),
        other => format!("hardware ({other})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_validation() {
        assert!(validate_command_volume(0.0).is_ok());
        assert!(validate_command_volume(1.0).is_ok());
        assert!(validate_command_volume(1.5).is_err());
        assert!(validate_command_volume(-0.1).is_err());
    }

    #[test]
    fn seek_validation() {
        assert!(validate_seek_target(10.0, 0.0).is_ok());
        assert!(validate_seek_target(10.0, 100.0).is_ok());
        assert!(validate_seek_target(101.0, 100.0).is_err());
        assert!(validate_seek_target(-1.0, 100.0).is_err());
        assert!(validate_seek_target(f64::NAN, 100.0).is_err());
    }

    #[test]
    fn decode_labels() {
        assert_eq!(decode_label(""), "software (CPU)");
        assert_eq!(decode_label("no"), "software (CPU)");
        assert_eq!(decode_label("videotoolbox"), "hardware (videotoolbox)");
        assert_eq!(decode_label("d3d11va"), "hardware (d3d11va)");
    }

    #[test]
    fn player_event_state_roundtrip() {
        let event = PlayerEvent::StateChanged(PlaybackState::Failed("boom".into()));
        assert_eq!(
            event,
            PlayerEvent::StateChanged(PlaybackState::Failed("boom".into()))
        );
    }
}
