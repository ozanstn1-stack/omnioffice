//! Hardened LAN QR Wireless Presenter Remote server (zero new dependencies).
//!
//! Serves a self-contained zero-install mobile HTML5 remote page and JSON
//! state/action endpoints protected by a fresh 128-bit session token generated
//! on every `start()`. Stops cleanly when `presenter_remote_stop` is called.

use crate::presenter_remote_html::REMOTE_HTML;
use pdfcore::error::PdfError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

const MAX_REQUEST_BYTES: usize = 8 * 1024;
const MAX_ACTION_QUEUE: usize = 32;
const IO_TIMEOUT_MS: u64 = 1_500;
const ALLOWED_ACTIONS: [&str; 7] = ["next", "prev", "blackout", "whiteout", "clearShade", "goto", "exit"];

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresenterStateInput {
    pub slide_index: u32,
    pub total_slides: u32,
    pub title: String,
    pub notes: String,
    pub shade: String,
    #[cfg_attr(feature = "bindings", specta(type = specta_typescript::Number))]
    pub elapsed_ms: u64,
    pub active: bool,
}

impl Default for PresenterStateInput {
    fn default() -> Self {
        Self {
            slide_index: 0,
            total_slides: 1,
            title: "OmniOffice".to_string(),
            notes: String::new(),
            shade: "none".to_string(),
            elapsed_ms: 0,
            active: false,
        }
    }
}

#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresenterRemoteInfo {
    pub running: bool,
    pub url: Option<String>,
    pub token: Option<String>,
    pub port: Option<u16>,
    pub qr_svg: Option<String>,
}

impl PresenterRemoteInfo {
    fn stopped() -> Self {
        Self { running: false, url: None, token: None, port: None, qr_svg: None }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresenterActionEvent {
    pub action: String,
    pub slide_index: Option<u32>,
}

struct SharedRemote {
    token: String,
    state: Mutex<PresenterStateInput>,
    actions: Mutex<VecDeque<PresenterActionEvent>>,
    app: Option<AppHandle>,
}

struct ServerHandle {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    shared: Arc<SharedRemote>,
    info: PresenterRemoteInfo,
}

impl ServerHandle {
    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

static SERVER: OnceLock<Mutex<Option<ServerHandle>>> = OnceLock::new();

fn server_slot() -> &'static Mutex<Option<ServerHandle>> {
    SERVER.get_or_init(|| Mutex::new(None))
}

fn generate_session_token() -> String {
    let mut hasher = Sha256::new();
    hasher.update(uuid::Uuid::new_v4().as_bytes());
    hasher.update(uuid::Uuid::new_v4().as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(32);
    for byte in &digest[..16] {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

pub(crate) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn parse_query_param(target: &str, key: &str) -> Option<String> {
    let (_, query) = target.split_once('?')?;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=')?;
        if k == key {
            return Some(v.to_string());
        }
    }
    None
}

fn write_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Cache-Control: no-store\r\n\
         Referrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'\r\n\
         \r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn handle_client(mut stream: TcpStream, shared: &Arc<SharedRemote>) {
    let timeout = Some(Duration::from_millis(IO_TIMEOUT_MS));
    let _ = stream.set_read_timeout(timeout);
    let _ = stream.set_write_timeout(timeout);

    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];
    let mut header_end: Option<usize> = None;
    let mut content_length: usize = 0;

    loop {
        if buf.len() >= MAX_REQUEST_BYTES {
            write_response(&mut stream, "413 Payload Too Large", "text/plain; charset=utf-8", b"Request too large");
            return;
        }
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                let allowed = (MAX_REQUEST_BYTES - buf.len()).min(n);
                buf.extend_from_slice(&chunk[..allowed]);
                if header_end.is_none() {
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = Some(pos + 4);
                        let head_str = String::from_utf8_lossy(&buf[..pos]);
                        for line in head_str.lines().skip(1) {
                            if let Some((k, v)) = line.split_once(':') {
                                if k.trim().eq_ignore_ascii_case("content-length") {
                                    content_length = v.trim().parse::<usize>().unwrap_or(0);
                                }
                            }
                        }
                    }
                }
                if let Some(end) = header_end {
                    if buf.len() >= end + content_length {
                        break;
                    }
                }
            }
            Err(_) => break,
        }
    }

    let Some(end) = header_end else {
        write_response(&mut stream, "400 Bad Request", "text/plain; charset=utf-8", b"Bad request");
        return;
    };
    if content_length > MAX_REQUEST_BYTES {
        write_response(&mut stream, "413 Payload Too Large", "text/plain; charset=utf-8", b"Body too large");
        return;
    }

    let head = String::from_utf8_lossy(&buf[..end - 4]);
    let mut lines = head.lines();
    let Some(req_line) = lines.next() else {
        write_response(&mut stream, "400 Bad Request", "text/plain; charset=utf-8", b"Missing request line");
        return;
    };
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    let path = target.split('?').next().unwrap_or("/");

    let mut header_token: Option<String> = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("x-presenter-token") {
                header_token = Some(v.trim().to_string());
            }
        }
    }
    let body = &buf[end..buf.len().min(end + content_length)];

    match (method, path) {
        ("GET", "/") => {
            let candidate = parse_query_param(target, "t").or(header_token);
            let authorized =
                candidate.as_deref().is_some_and(|tok| constant_time_eq(tok.as_bytes(), shared.token.as_bytes()));
            if !authorized {
                write_response(&mut stream, "401 Unauthorized", "text/plain; charset=utf-8", b"Unauthorized");
                return;
            }
            write_response(&mut stream, "200 OK", "text/html; charset=utf-8", REMOTE_HTML.as_bytes());
        }
        ("GET", "/api/state") => {
            let authorized =
                header_token.as_deref().is_some_and(|tok| constant_time_eq(tok.as_bytes(), shared.token.as_bytes()));
            if !authorized {
                write_response(&mut stream, "401 Unauthorized", "application/json", br#"{"error":"unauthorized"}"#);
                return;
            }
            let view = shared.state.lock().map(|g| g.clone()).unwrap_or_default();
            let json = serde_json::to_vec(&view).unwrap_or_else(|_| b"{}".to_vec());
            write_response(&mut stream, "200 OK", "application/json; charset=utf-8", &json);
        }
        ("POST", "/api/action") => {
            let authorized =
                header_token.as_deref().is_some_and(|tok| constant_time_eq(tok.as_bytes(), shared.token.as_bytes()));
            if !authorized {
                write_response(&mut stream, "401 Unauthorized", "application/json", br#"{"error":"unauthorized"}"#);
                return;
            }
            let Ok(event) = serde_json::from_slice::<PresenterActionEvent>(body) else {
                write_response(&mut stream, "400 Bad Request", "application/json", br#"{"error":"invalid_json"}"#);
                return;
            };
            if !ALLOWED_ACTIONS.contains(&event.action.as_str()) {
                write_response(&mut stream, "400 Bad Request", "application/json", br#"{"error":"invalid_action"}"#);
                return;
            }
            if let Ok(mut queue) = shared.actions.lock() {
                if queue.len() >= MAX_ACTION_QUEUE {
                    queue.pop_front();
                }
                queue.push_back(event.clone());
            }
            if let Some(app) = &shared.app {
                let _ = app.emit("presenter:remote-action", &event);
            }
            write_response(&mut stream, "200 OK", "application/json", br#"{"ok":true}"#);
        }
        _ => {
            write_response(&mut stream, "404 Not Found", "text/plain; charset=utf-8", b"Not found");
        }
    }
}

fn spawn_server(
    bind_addr: &str,
    host_ip: &str,
    app: Option<AppHandle>,
    initial_state: PresenterStateInput,
) -> Result<ServerHandle, PdfError> {
    let listener = TcpListener::bind(bind_addr)
        .map_err(|e| PdfError::Internal(format!("Could not start presenter remote server: {e}")))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| PdfError::Internal(format!("Could not configure presenter remote socket: {e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| PdfError::Internal(format!("Could not read presenter remote port: {e}")))?
        .port();
    let token = generate_session_token();
    let url = format!("http://{host_ip}:{port}/?t={token}");
    let qr_svg = pdfcore::qr::encode_qr_svg(&url, 180)
        .map_err(|e| PdfError::Internal(format!("Could not render presenter remote QR: {e}")))?;

    let shared = Arc::new(SharedRemote {
        token: token.clone(),
        state: Mutex::new(initial_state),
        actions: Mutex::new(VecDeque::new()),
        app,
    });
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = Arc::clone(&stop);
    let thread_shared = Arc::clone(&shared);
    let join = thread::spawn(move || {
        while !thread_stop.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    handle_client(stream, &thread_shared);
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(30));
                }
                Err(_) => break,
            }
        }
    });

    Ok(ServerHandle {
        stop,
        join: Some(join),
        shared,
        info: PresenterRemoteInfo {
            running: true,
            url: Some(url),
            token: Some(token),
            port: Some(port),
            qr_svg: Some(qr_svg),
        },
    })
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn presenter_remote_start(app: AppHandle, state: PresenterStateInput) -> Result<PresenterRemoteInfo, PdfError> {
    let mut slot = server_slot().lock().map_err(|_| PdfError::Internal("Remote lock poisoned".into()))?;
    if let Some(mut existing) = slot.take() {
        existing.shutdown();
    }
    let ip = crate::lan_sync::local_lan_ipv4().unwrap_or_else(|| "127.0.0.1".to_string());
    let handle = spawn_server("0.0.0.0:0", &ip, Some(app), state)?;
    let info = handle.info.clone();
    *slot = Some(handle);
    Ok(info)
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn presenter_remote_update_state(state: PresenterStateInput) -> Result<(), PdfError> {
    let slot = server_slot().lock().map_err(|_| PdfError::Internal("Remote lock poisoned".into()))?;
    if let Some(handle) = slot.as_ref() {
        if let Ok(mut guard) = handle.shared.state.lock() {
            *guard = state;
        }
    }
    Ok(())
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn presenter_remote_stop() -> Result<(), PdfError> {
    let mut slot = server_slot().lock().map_err(|_| PdfError::Internal("Remote lock poisoned".into()))?;
    if let Some(mut existing) = slot.take() {
        existing.shutdown();
    }
    Ok(())
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn presenter_remote_status() -> PresenterRemoteInfo {
    server_slot()
        .lock()
        .ok()
        .and_then(|slot| slot.as_ref().map(|h| h.info.clone()))
        .unwrap_or_else(PresenterRemoteInfo::stopped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw_http(port: u16, req: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect loopback");
        stream.set_read_timeout(Some(Duration::from_secs(2))).expect("timeout");
        stream.write_all(req.as_bytes()).expect("write");
        stream.flush().expect("flush");
        let mut out = String::new();
        let _ = stream.read_to_string(&mut out);
        out
    }

    #[test]
    fn constant_time_token_check_and_html_has_no_external_urls() {
        assert!(constant_time_eq(b"abcdef", b"abcdef"));
        assert!(!constant_time_eq(b"abcdef", b"abcdeg"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
        assert!(!REMOTE_HTML.contains("http://"));
        assert!(!REMOTE_HTML.contains("https://"));
        assert!(!REMOTE_HTML.contains("innerHTML"));
    }

    #[test]
    fn presenter_remote_enforces_token_serves_html_and_validates_actions() {
        let state = PresenterStateInput {
            slide_index: 1,
            total_slides: 5,
            title: "Demo Deck".into(),
            notes: "Talk slowly".into(),
            shade: "none".into(),
            elapsed_ms: 12_000,
            active: true,
        };
        let mut handle = spawn_server("127.0.0.1:0", "127.0.0.1", None, state).expect("start server");
        let port = handle.info.port.expect("port");
        let token = handle.info.token.clone().expect("token");
        assert_eq!(token.len(), 32);
        assert!(handle.info.qr_svg.as_deref().unwrap_or("").contains("<svg"));

        // Missing or wrong token rejected.
        let unauth_root = raw_http(port, "GET / HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert!(unauth_root.starts_with("HTTP/1.1 401"));
        let bad_root = raw_http(port, "GET /?t=deadbeef HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert!(bad_root.starts_with("HTTP/1.1 401"));
        let unauth_state = raw_http(port, "GET /api/state HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert!(unauth_state.starts_with("HTTP/1.1 401"));

        // Valid token serves HTML with CSP and zero external URLs.
        let ok_html = raw_http(port, &format!("GET /?t={token} HTTP/1.1\r\nHost: localhost\r\n\r\n"));
        assert!(ok_html.starts_with("HTTP/1.1 200"));
        assert!(ok_html.contains("Content-Security-Policy:"));
        assert!(ok_html.contains("history.replaceState"));

        // State JSON returns live presenter state.
        let ok_state = raw_http(
            port,
            &format!("GET /api/state HTTP/1.1\r\nHost: localhost\r\nX-Presenter-Token: {token}\r\n\r\n"),
        );
        assert!(ok_state.starts_with("HTTP/1.1 200"));
        assert!(ok_state.contains("Demo Deck"));
        assert!(ok_state.contains("Talk slowly"));

        // Invalid action rejected with 400.
        let bad_body = r#"{"action":"deleteAll"}"#;
        let bad_action = raw_http(
            port,
            &format!(
                "POST /api/action HTTP/1.1\r\nHost: localhost\r\nX-Presenter-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{bad_body}",
                bad_body.len()
            ),
        );
        assert!(bad_action.starts_with("HTTP/1.1 400"));

        // Valid action accepted and queued.
        let good_body = r#"{"action":"goto","slideIndex":3}"#;
        let good_action = raw_http(
            port,
            &format!(
                "POST /api/action HTTP/1.1\r\nHost: localhost\r\nX-Presenter-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{good_body}",
                good_body.len()
            ),
        );
        assert!(good_action.starts_with("HTTP/1.1 200"));
        let queued = handle.shared.actions.lock().expect("queue").pop_front().expect("event");
        assert_eq!(queued.action, "goto");
        assert_eq!(queued.slide_index, Some(3));

        handle.shutdown();
    }
}
