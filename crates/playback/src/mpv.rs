use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_double, c_int, c_void};
use std::sync::mpsc::Sender;

use ultratube_core::{Error, Result};
use ultratube_resolver::ResolvedSource;

use super::engine::{PlaybackState, PlaybackStats, PlayerCommand, PlayerEvent, decode_label};

const MPV_FORMAT_STRING: c_int = 1;
const MPV_FORMAT_FLAG: c_int = 3;
const MPV_FORMAT_INT64: c_int = 4;
const MPV_FORMAT_DOUBLE: c_int = 5;

const MPV_EVENT_NONE: c_int = 0;
const MPV_EVENT_SHUTDOWN: c_int = 1;
const MPV_EVENT_FILE_LOADED: c_int = 8;
const MPV_EVENT_END_FILE: c_int = 7;
const MPV_EVENT_PLAYBACK_RESTART: c_int = 21;
const MPV_EVENT_PROPERTY_CHANGE: c_int = 22;

const MPV_END_FILE_REASON_EOF: c_int = 0;
const MPV_END_FILE_REASON_ERROR: c_int = 3;

unsafe extern "C" {
    fn mpv_create() -> *mut c_void;
    fn mpv_initialize(ctx: *mut c_void) -> c_int;
    fn mpv_terminate_destroy(ctx: *mut c_void);
    fn mpv_command(ctx: *mut c_void, args: *const *const c_char) -> c_int;
    fn mpv_set_property(
        ctx: *mut c_void,
        name: *const c_char,
        format: c_int,
        data: *mut c_void,
    ) -> c_int;
    fn mpv_observe_property(
        ctx: *mut c_void,
        reply_userdata: u64,
        name: *const c_char,
        format: c_int,
    ) -> c_int;
    fn mpv_wait_event(ctx: *mut c_void, timeout: c_double) -> *mut MpvEvent;
    fn mpv_error_string(code: c_int) -> *const c_char;
    fn mpv_free(data: *mut c_void);
}

#[repr(C)]
struct MpvEvent {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct MpvEventProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct MpvEventEndFile {
    reason: c_int,
    error: c_int,
}

pub struct MpvEngine {
    ctx: *mut c_void,
    event_thread: Option<std::thread::JoinHandle<()>>,
}

unsafe impl Send for MpvEngine {}

fn mpv_result(code: c_int) -> Result<()> {
    if code < 0 {
        let msg = unsafe { CStr::from_ptr(mpv_error_string(code)) };
        return Err(Error::Playback(format!(
            "libmpv: {}",
            msg.to_string_lossy()
        )));
    }
    Ok(())
}

impl MpvEngine {
    pub fn new(events: Sender<PlayerEvent>, wid: Option<i64>) -> Result<Self> {
        let ctx = unsafe { mpv_create() };
        if ctx.is_null() {
            return Err(Error::Playback("libmpv: context creation failed".into()));
        }
        let engine = MpvEngine {
            ctx,
            event_thread: None,
        };
        engine.set_option_string("terminal", "no")?;
        engine.set_option_string("msg-level", "all=no")?;
        engine.set_option_string("ytdl", "no")?;
        engine.set_option_string("hwdec", "auto-safe")?;
        engine.set_option_string("vo", "gpu")?;
        if let Some(wid) = wid {
            engine.set_option_string("wid", &wid.to_string())?;
        }
        mpv_result(unsafe { mpv_initialize(ctx) })?;
        engine.observe("time-pos", MPV_FORMAT_DOUBLE)?;
        engine.observe("duration", MPV_FORMAT_DOUBLE)?;
        engine.observe("pause", MPV_FORMAT_FLAG)?;
        engine.observe("hwdec-current", MPV_FORMAT_STRING)?;
        engine.observe("video-codec", MPV_FORMAT_STRING)?;
        engine.observe("video-params/w", MPV_FORMAT_INT64)?;
        engine.observe("video-params/h", MPV_FORMAT_INT64)?;
        engine.observe("estimated-vf-fps", MPV_FORMAT_DOUBLE)?;
        engine.observe("frame-drop-count", MPV_FORMAT_INT64)?;
        let event_thread = engine.spawn_event_thread(events)?;
        Ok(MpvEngine {
            ctx,
            event_thread: Some(event_thread),
        })
    }

    fn spawn_event_thread(
        &self,
        events: Sender<PlayerEvent>,
    ) -> Result<std::thread::JoinHandle<()>> {
        let ctx_addr = self.ctx as usize;
        std::thread::Builder::new()
            .name("ultratube-mpv-events".into())
            .spawn(move || {
                let ctx = ctx_addr as *mut c_void;
                event_loop(ctx, events)
            })
            .map_err(|e| Error::Playback(e.to_string()))
    }

    fn observe(&self, name: &str, format: c_int) -> Result<()> {
        let cname = CString::new(name).map_err(|e| Error::Playback(e.to_string()))?;
        mpv_result(unsafe { mpv_observe_property(self.ctx, 0, cname.as_ptr(), format) })
    }

    fn set_option_string(&self, name: &str, value: &str) -> Result<()> {
        let cname = CString::new(name).map_err(|e| Error::Playback(e.to_string()))?;
        let cvalue = CString::new(value).map_err(|e| Error::Playback(e.to_string()))?;
        mpv_result(unsafe {
            mpv_set_property(
                self.ctx,
                cname.as_ptr(),
                MPV_FORMAT_STRING,
                cvalue.as_ptr() as *mut c_void,
            )
        })
    }

    fn set_property_string(&self, name: &str, value: &str) -> Result<()> {
        self.set_option_string(name, value)
    }

    fn set_property_flag(&self, name: &str, value: bool) -> Result<()> {
        let cname = CString::new(name).map_err(|e| Error::Playback(e.to_string()))?;
        let mut value: c_int = value as c_int;
        mpv_result(unsafe {
            mpv_set_property(
                self.ctx,
                cname.as_ptr(),
                MPV_FORMAT_FLAG,
                &mut value as *mut c_int as *mut c_void,
            )
        })
    }

    fn set_property_double(&self, name: &str, value: f64) -> Result<()> {
        let cname = CString::new(name).map_err(|e| Error::Playback(e.to_string()))?;
        let mut value = value;
        mpv_result(unsafe {
            mpv_set_property(
                self.ctx,
                cname.as_ptr(),
                MPV_FORMAT_DOUBLE,
                &mut value as *mut f64 as *mut c_void,
            )
        })
    }

    fn command(&self, args: &[&str]) -> Result<()> {
        let mut cargs: Vec<CString> = Vec::with_capacity(args.len() + 1);
        for arg in args {
            cargs.push(CString::new(*arg).map_err(|e| Error::Playback(e.to_string()))?);
        }
        let mut arg_ptrs: Vec<*const c_char> = cargs.iter().map(|arg| arg.as_ptr()).collect();
        arg_ptrs.push(std::ptr::null());
        mpv_result(unsafe { mpv_command(self.ctx, arg_ptrs.as_ptr()) })
    }

    /// Disable/enable video decoding+rendering for the next load (Music Mode
    /// plays the resolved stream without touching the video track).
    pub fn set_video_output(&mut self, enabled: bool) -> Result<()> {
        self.set_property_string("vid", if enabled { "auto" } else { "no" })
    }

    pub fn load(&mut self, source: &ResolvedSource) -> Result<()> {
        if source.video_url.is_empty() {
            return Err(Error::InvalidInput(
                "resolved source has no playable url".into(),
            ));
        }
        self.set_property_string("audio-file", "")?;
        if let Some(audio) = &source.audio_url {
            self.set_property_string("audio-file", audio)?;
        }
        if let Some(agent) = &source.user_agent {
            self.set_property_string("user-agent", agent)?;
        }
        if let Some(referrer) = &source.referrer {
            self.set_property_string("referrer", referrer)?;
        }
        self.command(&["loadfile", source.video_url.as_str(), "replace"])
    }

    pub fn shutdown(&mut self) {
        if !self.ctx.is_null() {
            unsafe { mpv_terminate_destroy(self.ctx) };
            self.ctx = std::ptr::null_mut();
        }
        if let Some(handle) = self.event_thread.take() {
            let _ = handle.join();
        }
    }

    pub fn execute(&mut self, command: &PlayerCommand) -> Result<()> {
        match command {
            PlayerCommand::Play => self.set_property_flag("pause", false),
            PlayerCommand::Pause => self.set_property_flag("pause", true),
            PlayerCommand::SeekSeconds(seconds) => {
                let target = format!("{seconds:.3}");
                self.command(&["seek", target.as_str(), "absolute"])
            }
            PlayerCommand::SetVolume(volume) => {
                if !(0.0..=1.0).contains(volume) {
                    return Err(Error::InvalidInput(format!(
                        "volume out of range: {volume}"
                    )));
                }
                self.set_property_double("volume", *volume as f64 * 100.0)
            }
            PlayerCommand::Stop => self.command(&["stop"]),
        }
    }
}

fn event_loop(ctx: *mut c_void, events: Sender<PlayerEvent>) {
    let mut stats = PlaybackStats::default();
    loop {
        let event = unsafe { mpv_wait_event(ctx, 0.5) };
        if event.is_null() {
            continue;
        }
        let event_id = unsafe { (*event).event_id };
        match event_id {
            MPV_EVENT_SHUTDOWN => break,
            MPV_EVENT_NONE => {}
            MPV_EVENT_FILE_LOADED => {
                if events
                    .send(PlayerEvent::StateChanged(PlaybackState::Buffering))
                    .is_err()
                {
                    break;
                }
            }
            MPV_EVENT_PLAYBACK_RESTART => {
                if events
                    .send(PlayerEvent::StateChanged(PlaybackState::Playing))
                    .is_err()
                {
                    break;
                }
            }
            MPV_EVENT_END_FILE => unsafe {
                let data = (*event).data as *mut MpvEventEndFile;
                let (reason, error) = if data.is_null() {
                    (MPV_END_FILE_REASON_EOF, 0)
                } else {
                    ((*data).reason, (*data).error)
                };
                let state = if reason == MPV_END_FILE_REASON_ERROR && error < 0 {
                    let msg = CStr::from_ptr(mpv_error_string(error))
                        .to_string_lossy()
                        .to_string();
                    PlaybackState::Failed(msg)
                } else {
                    PlaybackState::Ended
                };
                if events.send(PlayerEvent::StateChanged(state)).is_err() {
                    break;
                }
            },
            MPV_EVENT_PROPERTY_CHANGE => unsafe {
                let prop = (*event).data as *mut MpvEventProperty;
                if prop.is_null() || (*prop).name.is_null() {
                    continue;
                }
                let name = CStr::from_ptr((*prop).name).to_string_lossy().to_string();
                let event = match (name.as_str(), (*prop).format) {
                    ("time-pos", MPV_FORMAT_DOUBLE) => {
                        let value = *((*prop).data as *mut f64);
                        PlayerEvent::PositionChanged(value)
                    }
                    ("duration", MPV_FORMAT_DOUBLE) => {
                        let value = *((*prop).data as *mut f64);
                        PlayerEvent::DurationChanged(value)
                    }
                    ("pause", MPV_FORMAT_FLAG) => {
                        let paused = *((*prop).data as *mut c_int) != 0;
                        PlayerEvent::StateChanged(if paused {
                            PlaybackState::Paused
                        } else {
                            PlaybackState::Playing
                        })
                    }
                    ("hwdec-current", MPV_FORMAT_STRING) => {
                        let raw = (*prop).data as *mut c_char;
                        if raw.is_null() {
                            continue;
                        }
                        let value = CStr::from_ptr(raw).to_string_lossy().to_string();
                        mpv_free(raw as *mut c_void);
                        PlayerEvent::DecodeChanged(decode_label(&value))
                    }
                    ("video-codec", MPV_FORMAT_STRING) => {
                        let raw = (*prop).data as *mut c_char;
                        if raw.is_null() {
                            continue;
                        }
                        stats.codec = CStr::from_ptr(raw).to_string_lossy().to_string();
                        mpv_free(raw as *mut c_void);
                        PlayerEvent::StatsChanged(stats.clone())
                    }
                    ("video-params/w", MPV_FORMAT_INT64) => {
                        stats.width = *((*prop).data as *mut i64);
                        PlayerEvent::StatsChanged(stats.clone())
                    }
                    ("video-params/h", MPV_FORMAT_INT64) => {
                        stats.height = *((*prop).data as *mut i64);
                        PlayerEvent::StatsChanged(stats.clone())
                    }
                    ("estimated-vf-fps", MPV_FORMAT_DOUBLE) => {
                        stats.fps = *((*prop).data as *mut f64);
                        PlayerEvent::StatsChanged(stats.clone())
                    }
                    ("frame-drop-count", MPV_FORMAT_INT64) => {
                        stats.dropped = *((*prop).data as *mut i64);
                        PlayerEvent::StatsChanged(stats.clone())
                    }
                    _ => continue,
                };
                if events.send(event).is_err() {
                    break;
                }
            },
            _ => {}
        }
    }
}

pub fn shutdown_hint() -> &'static str {
    "libmpv resources are released on Drop via mpv_terminate_destroy"
}
