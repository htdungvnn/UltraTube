use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use ultratube_core::models::validate_video_id;
use ultratube_core::{Error, Result};

pub const EMBED_BASE: &str = "https://www.youtube-nocookie.com/embed/";
pub const PLAYER_FRAME_ORIGIN: &str = "https://www.youtube-nocookie.com";

pub fn build_embed_url(video_id: &str, origin: &str, autoplay: bool, start_seconds: u64) -> Result<String> {
    if !validate_video_id(video_id) {
        return Err(Error::InvalidInput(format!("invalid video id: {video_id:?}")));
    }
    if !origin.starts_with("http://127.0.0.1:") && !origin.starts_with("https://") {
        return Err(Error::InvalidInput(format!("invalid origin: {origin:?}")));
    }
    let autoplay_param = if autoplay { "1" } else { "0" };
    Ok(format!(
        "{EMBED_BASE}{video_id}?autoplay={autoplay_param}&origin={origin}&playsinline=1&start={start_seconds}"
    ))
}

pub fn iframe_api_command(func: &str, args: &[&str]) -> Result<String> {
    if func.is_empty() || !func.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(Error::InvalidInput(format!("invalid player function: {func:?}")));
    }
    let payload = serde::json!({
        "event": "command",
        "func": func,
        "args": args,
    });
    serde_json::to_string(&payload).map_err(|e| Error::Data(e.to_string()))
}

pub struct EmbedServer {
    port: u16,
    origin: String,
    shutdown: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl EmbedServer {
    pub fn start() -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let shutdown = Arc::new(AtomicBool::new(false));
        let shutdown_thread = shutdown.clone();
        let handle = std::thread::Builder::new()
            .name("ultratube-embed".into())
            .spawn(move || serve_loop(listener, shutdown_thread))
            .map_err(|e| Error::Playback(e.to_string()))?;
        Ok(Self {
            port,
            origin: format!("http://127.0.0.1:{port}"),
            shutdown,
            handle: Some(handle),
        })
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn player_url(&self, video_id: &str) -> Result<String> {
        if !validate_video_id(video_id) {
            return Err(Error::InvalidInput(format!("invalid video id: {video_id:?}")));
        }
        Ok(format!("{}/player/{video_id}", self.origin))
    }

    pub fn shutdown(mut self) {
        self.stop();
    }

    fn stop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for EmbedServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn serve_loop(listener: TcpListener, shutdown: Arc<AtomicBool>) {
    for stream in listener.incoming() {
        if shutdown.load(Ordering::Relaxed) {
            break;
        }
        match stream {
            Ok(stream) => {
                let shutdown = shutdown.clone();
                let _ = std::thread::Builder::new()
                    .name("ultratube-embed-conn".into())
                    .spawn(move || handle_conn(stream, shutdown));
            }
            Err(_) => break,
        }
    }
}

fn handle_conn(mut stream: TcpStream, shutdown: Arc<AtomicBool>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    if shutdown.load(Ordering::Relaxed) {
        return;
    }
    let Some(request) = read_request(&mut stream) else {
        return;
    };
    let Some(path) = request.path.as_deref() else {
        return;
    };
    if request.method.as_deref() != Some("GET") {
        let _ = write_simple(&mut stream, "405 Method Not Allowed", "text/plain", "method not allowed");
        return;
    }
    let Some(video_id) = path.strip_prefix("/player/") else {
        let _ = write_simple(&mut stream, "404 Not Found", "text/plain", "not found");
        return;
    };
    if !validate_video_id(video_id) {
        let _ = write_simple(&mut stream, "404 Not Found", "text/plain", "invalid video id");
        return;
    }
    let origin = request.host.unwrap_or_default();
    let Ok(embed_url) = build_embed_url(video_id, &origin, true, 0) else {
        let _ = write_simple(&mut stream, "404 Not Found", "text/plain", "invalid video id");
        return;
    };
    let html = player_page(video_id, &origin, &embed_url);
    let _ = write_simple(&mut stream, "200 OK", "text/html; charset=utf-8", &html);
}

struct RawRequest {
    method: Option<String>,
    path: Option<String>,
    host: Option<String>,
}

fn read_request(stream: &mut TcpStream) -> Option<RawRequest> {
    let mut buf = [0u8; 1024];
    let mut raw: Vec<u8> = Vec::with_capacity(1024);
    loop {
        if raw.len() > 8 * 1024 {
            return None;
        }
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if raw.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            Err(_) => return None,
        }
    }
    let text = String::from_utf8_lossy(&raw);
    let mut lines = text.lines();
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let path = target.split('?').next().map(str::to_string);
    let host = lines
        .take(64)
        .find_map(|line| line.strip_prefix("Host:").map(str::trim))
        .map(str::to_string);
    Some(RawRequest { method: Some(method), path, host })
}

fn player_page(video_id: &str, origin: &str, embed_url: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>UltraTube</title>\
<style>html,body{{margin:0;padding:0;height:100%;background:#000}}iframe{{position:absolute;inset:0;width:100%;height:100%;border:0}}</style>\
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; frame-src {PLAYER_FRAME_ORIGIN} https://www.youtube.com; script-src 'none'; style-src 'unsafe-inline'; img-src 'none'; connect-src 'none'\">\
<meta name=\"referrer\" content=\"strict-origin-when-cross-origin\">\
</head><body><iframe id=\"player\" src=\"{embed_url}\" allow=\"autoplay; fullscreen; encrypted-media; picture-in-picture\" allowfullscreen></iframe>\
<script>document.addEventListener('click',function(){{}});</script>\
<!--origin={origin} video={video_id}-->\
</body></html>"
    )
}

fn write_simple(stream: &mut TcpStream, status: &str, content_type: &str, body: &str) -> std::io::Result<()> {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes())?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    #[test]
    fn embed_url_validates_input() {
        let url = build_embed_url("dQw4w9WgXcQ", "http://127.0.0.1:41234", true, 30).expect("valid");
        assert!(url.starts_with("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?"));
        assert!(url.contains("autoplay=1"));
        assert!(url.contains("origin=http://127.0.0.1:41234"));
        assert!(url.contains("start=30"));
        assert!(build_embed_url("bad id", "http://127.0.0.1:1", true, 0).is_err());
        assert!(build_embed_url("dQw4w9WgXcQ", "ftp://x", true, 0).is_err());
    }

    #[test]
    fn iframe_commands_serialize_official_protocol() {
        let cmd = iframe_api_command("pauseVideo", &[]).expect("valid");
        assert_eq!(cmd, r#"{"event":"command","func":"pauseVideo","args":[]}"#);
        let seek = iframe_api_command("seekTo", &["42"]).expect("valid");
        assert!(seek.contains(r#""func":"seekTo""#));
        assert!(iframe_api_command("eval;alert(1)", &[]).is_err());
        assert!(iframe_api_command("", &[]).is_err());
    }

    #[test]
    fn serves_official_embed_page_on_loopback() {
        let server = EmbedServer::start().expect("start");
        let url = server.player_url("dQw4w9WgXcQ").expect("url");
        let mut stream = TcpStream::connect(("127.0.0.1", url.rsplit(':').next().and_then(|p| p.parse::<u16>().ok()).expect("port"))).expect("connect");
        let _ = write!(stream, "GET /player/dQw4w9WgXcQ HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
        let mut response = String::new();
        let _ = stream.read_to_string(&mut response);
        assert!(response.starts_with("HTTP/1.1 200 OK"));
        assert!(response.contains("youtube-nocookie.com/embed/dQw4w9WgXcQ"));
        assert!(response.contains("Content-Security-Policy"));

        let mut stream = TcpStream::connect(("127.0.0.1", server.port)).expect("connect");
        let _ = write!(stream, "GET /player/INVALID_ID HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
        let mut response = String::new();
        let _ = stream.read_to_string(&mut response);
        assert!(response.contains("404"));

        server.shutdown();
    }

    #[test]
    fn rejects_non_player_paths() {
        let server = EmbedServer::start().expect("start");
        let mut stream = TcpStream::connect(("127.0.0.1", server.port)).expect("connect");
        let _ = write!(stream, "GET /etc/passwd HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
        let mut response = String::new();
        let _ = stream.read_to_string(&mut response);
        assert!(response.contains("404"));
        drop(server);
    }
}
