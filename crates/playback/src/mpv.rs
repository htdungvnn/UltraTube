#![cfg(feature = "native-playback")]

use std::ffi::CString;
use std::os::raw::{c_char, c_double, c_int, c_void};

use ultratube_core::{Error, Result};

use super::engine::{PlaybackCommand, PlaybackEngine, PlaybackSource};

const MPV_FORMAT_STRING: c_int = 1;
const MPV_FORMAT_FLAG: c_int = 3;
const MPV_FORMAT_DOUBLE: c_int = 5;

unsafe extern "C" {
    fn mpv_create() -> *mut c_void;
    fn mpv_initialize(ctx: *mut c_void) -> c_int;
    fn mpv_terminate_destroy(ctx: *mut c_void);
    fn mpv_command(ctx: *mut c_void, args: *const *const c_char) -> c_int;
    fn mpv_set_property(ctx: *mut c_void, name: *const c_char, format: c_int, data: *mut c_void) -> c_int;
    fn mpv_error_string(code: c_int) -> *const c_char;
}

pub struct MpvEngine {
    ctx: *mut c_void,
}

unsafe impl Send for MpvEngine {}

fn mpv_result(code: c_int) -> Result<()> {
    if code < 0 {
        let msg = unsafe { std::ffi::CStr::from_ptr(mpv_error_string(code)) };
        return Err(Error::Playback(format!(
            "libmpv: {}",
            msg.to_string_lossy()
        )));
    }
    Ok(())
}

impl MpvEngine {
    pub fn new() -> Result<Self> {
        let ctx = unsafe { mpv_create() };
        if ctx.is_null() {
            return Err(Error::Playback("libmpv: context creation failed".into()));
        }
        let engine = MpvEngine { ctx };
        engine.set_option_string("hwdec", "auto-safe")?;
        engine.set_option_string("vo", "gpu")?;
        mpv_result(unsafe { mpv_initialize(ctx) })?;
        Ok(engine)
    }

    fn set_option_string(&self, name: &str, value: &str) -> Result<()> {
        let cname = CString::new(name).map_err(|e| Error::Playback(e.to_string()))?;
        let cvalue = CString::new(value).map_err(|e| Error::Playback(e.to_string()))?;
        mpv_result(unsafe { mpv_set_property(self.ctx, cname.as_ptr(), MPV_FORMAT_STRING, cvalue.as_ptr() as *mut c_void) })
    }

    fn set_property_double(&self, name: &str, value: f64) -> Result<()> {
        let cname = CString::new(name).map_err(|e| Error::Playback(e.to_string()))?;
        let mut value = value;
        mpv_result(unsafe { mpv_set_property(self.ctx, cname.as_ptr(), MPV_FORMAT_DOUBLE, &mut value as *mut f64 as *mut c_void) })
    }

    fn set_property_flag(&self, name: &str, value: bool) -> Result<()> {
        let cname = CString::new(name).map_err(|e| Error::Playback(e.to_string()))?;
        let mut value: c_int = value as c_int;
        mpv_result(unsafe { mpv_set_property(self.ctx, cname.as_ptr(), MPV_FORMAT_FLAG, &mut value as *mut c_int as *mut c_void) })
    }

    fn command(&self, args: &[&str]) -> Result<()> {
        let mut cargs: Vec<CString> = Vec::with_capacity(args.len() + 1);
        for arg in args {
            cargs.push(CString::new(*arg).map_err(|e| Error::Playback(e.to_string()))?);
        }
        cargs.push(std::ptr::null().cast::<c_char>().unwrap());
        mpv_result(unsafe { mpv_command(self.ctx, cargs.as_ptr()) })
    }
}

impl Default for MpvEngine {
    fn default() -> Self {
        Self::new().expect("libmpv engine must initialize")
    }
}

impl PlaybackEngine for MpvEngine {
    fn load(&mut self, source: &PlaybackSource) -> Result<()> {
        match source {
            PlaybackSource::YouTube { video_id } => Err(Error::Playback(format!(
                "youtube playback must use the official embedded player, not libmpv (video {video_id})"
            ))),
            PlaybackSource::LocalFile { path } => {
                let path = path.to_string_lossy().to_string();
                self.command(&["loadfile", path.as_str()])
            }
            PlaybackSource::DirectStream { url } => self.command(&["loadfile", url.as_str()]),
        }
    }

    fn command(&mut self, command: &PlaybackCommand) -> Result<()> {
        match command {
            PlaybackCommand::Play => self.set_property_flag("pause", false),
            PlaybackCommand::Pause => self.set_property_flag("pause", true),
            PlaybackCommand::SeekSeconds(secs) => {
                let target = format!("{secs:.3}");
                self.command(&["seek", target.as_str(), "absolute"])
            }
            PlaybackCommand::SetVolume(volume) => {
                if !(0.0..=1.0).contains(volume) {
                    return Err(Error::InvalidInput(format!("volume out of range: {volume}")));
                }
                self.set_property_double("volume", volume * 100.0)
            }
            PlaybackCommand::Stop => self.command(&["stop"]),
        }
    }

    fn shutdown(&mut self) {
        if !self.ctx.is_null() {
            unsafe { mpv_terminate_destroy(self.ctx) };
            self.ctx = std::ptr::null_mut();
        }
    }
}

impl Drop for MpvEngine {
    fn drop(&mut self) {
        self.shutdown();
    }
}
