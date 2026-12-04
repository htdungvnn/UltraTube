#![cfg(target_os = "macos")]

use ultratube_core::{Error, Result};

pub struct WkWebViewAdapter {
    started: bool,
}

impl WkWebViewAdapter {
    pub fn new() -> Self {
        Self { started: false }
    }

    pub fn start(&mut self, embed_url: &str, origin: &str) -> Result<()> {
        if !embed_url.starts_with("https://www.youtube-nocookie.com/embed/") {
            return Err(Error::InvalidInput("embed url must be the official player".into()));
        }
        if !origin.starts_with("http://127.0.0.1:") {
            return Err(Error::InvalidInput("origin must be the loopback embed server".into()));
        }
        Err(Error::Playback(
            "WKWebView embedding is verified on macOS builds only; integration is scheduled for the playback phase on target hardware".into(),
        ))
    }

    pub fn is_started(&self) -> bool {
        self.started
    }
}

impl Default for WkWebViewAdapter {
    fn default() -> Self {
        Self::new()
    }
}
