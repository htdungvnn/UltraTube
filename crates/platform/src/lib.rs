pub mod macos;
pub mod windows;

pub fn webview_backend_name() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "WKWebView"
    }
    #[cfg(target_os = "windows")]
    {
        "WebView2"
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        "none (dev host)"
    }
}

pub fn webview_playback_available() -> bool {
    cfg!(any(target_os = "macos", target_os = "windows"))
}
