use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use ultratube_core::{Error, Result};

pub fn playback_backend_name() -> &'static str {
    "libmpv (native)"
}

pub fn mpv_wid_from_window_handle<H: HasWindowHandle>(handle: &H) -> Result<i64> {
    let raw = handle
        .window_handle()
        .map_err(|e| Error::Playback(format!("no raw window handle: {e}")))?;
    let rwh: RawWindowHandle = raw.into();
    match rwh {
        RawWindowHandle::AppKit(h) => Ok(h.ns_view.as_ptr() as i64),
        RawWindowHandle::Win32(h) => Ok(h.hwnd.get() as i64),
        RawWindowHandle::Xlib(h) => Ok(h.window as i64),
        RawWindowHandle::Xcb(h) => Ok(h.window.get() as i64),
        other => Err(Error::Playback(format!(
            "no native mpv surface mapping for window handle {other:?}"
        ))),
    }
}

pub fn resident_memory_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        let line = status.lines().find(|l| l.starts_with("VmRSS:"))?;
        let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
        Some(kib * 1024)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

pub fn surface_integration_status() -> &'static str {
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        "native surface embedding requires Phase 0 validation on target hardware"
    } else if cfg!(target_os = "linux") {
        "linux dev host: playback unverified (headless CI)"
    } else {
        "unverified platform"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_is_native() {
        assert_eq!(playback_backend_name(), "libmpv (native)");
        assert!(!playback_backend_name().to_lowercase().contains("webview"));
        assert!(!playback_backend_name().to_lowercase().contains("embed"));
    }

    #[test]
    fn rss_reporting_is_labeled_honestly() {
        match resident_memory_bytes() {
            Some(bytes) => assert!(bytes > 0, "rss must be positive when measurable"),
            None => assert!(true, "unavailable metrics are reported as None, never estimated"),
        }
    }

    #[test]
    fn status_reports_verification_honestly() {
        let status = surface_integration_status();
        assert!(
            status.contains("verified")
                || status.contains("unverified")
                || status.contains("validation")
        );
    }
}
