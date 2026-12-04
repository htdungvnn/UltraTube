#![cfg(target_os = "windows")]

use ultratube_core::{Error, Result};

pub struct WebView2Adapter {
    started: bool,
}

impl WebView2Adapter {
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
            "WebView2 embedding is verified on Windows builds only; integration is scheduled for the playback phase on target hardware".into(),
        ))
    }

    pub fn is_started(&self) -> bool {
        self.started
    }
}

impl Default for WebView2Adapter {
    fn default() -> Self {
        Self::new()
    }
}
