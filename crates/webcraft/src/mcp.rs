//! MCP (Model Context Protocol) support, so AI assistants can read and edit the open pages.
//!
//! * While the GUI runs (and MCP is switched on) a Streamable-HTTP endpoint listens on
//!   `http://127.0.0.1:7879/mcp`. Every JSON-RPC message is handed to the UI thread, which
//!   executes it against the open pages (so edits show up live and can be undone) and sends
//!   the reply back.
//! * `webcraft --mcp-bridge [url]` is a stdio MCP server that forwards to that endpoint, for
//!   clients that only launch commands (such as Claude Desktop).
//!
//! The endpoint only listens on localhost and rejects requests from web pages (any `Origin`
//! that is not localhost), so a website open in your browser can't talk to it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

pub const DEFAULT_PORT: u16 = 7879;
pub const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

/// One JSON-RPC message waiting for the UI thread. `reply` gets the response, or `None` for
/// notifications.
pub struct McpCall {
    pub msg: Value,
    pub reply: Sender<Option<Value>>,
}

pub struct McpServer {
    pub port: u16,
    rx: Receiver<McpCall>,
    stop: Arc<AtomicBool>,
}

impl McpServer {
    /// Starts listening on the first free port from 7879 upwards.
    pub fn start(ctx: egui::Context) -> std::io::Result<Self> {
        let listener = (DEFAULT_PORT..DEFAULT_PORT + 20)
            .find_map(|p| TcpListener::bind(("127.0.0.1", p)).ok())
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::AddrInUse, "no free port for the MCP server"))?;
        let port = listener.local_addr()?.port();
        let (tx, rx) = mpsc::channel::<McpCall>();
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        std::thread::Builder::new().name("webcraft-mcp".into()).spawn(move || {
            for stream in listener.incoming() {
                if stop2.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let tx = tx.clone();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let _ = handle_http(stream, &tx, &ctx);
                });
            }
        })?;
        Ok(Self { port, rx, stop })
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/mcp", self.port)
    }

    pub fn try_recv(&self) -> Option<McpCall> {
        self.rx.try_recv().ok()
    }
}

impl Drop for McpServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Wake the accept loop so the thread ends and the port is released.
        let _ = TcpStream::connect_timeout(&([127, 0, 0, 1], self.port).into(), Duration::from_millis(200));
    }
}

// ---------------------------------------------------------------------------------------------
// HTTP
// ---------------------------------------------------------------------------------------------

struct HttpRequest {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpRequest {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

fn read_request(stream: &TcpStream) -> std::io::Result<HttpRequest> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("/").to_string();
    let mut headers = Vec::new();
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 {
            break;
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let len: usize = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    if len > 32 * 1024 * 1024 {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "request too large"));
    }
    let mut body = vec![0; len];
    reader.read_exact(&mut body)?;
    Ok(HttpRequest { method, path, headers, body })
}

fn respond(stream: &mut TcpStream, status: &str, ctype: &str, extra: &str, body: &[u8]) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n{extra}\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    stream.flush()
}

/// Only local tools may call us; browsers always send an Origin header for cross-site requests.
fn origin_allowed(origin: Option<&str>) -> bool {
    let Some(o) = origin else { return true };
    let host = o.split("://").nth(1).unwrap_or(o);
    let host = host.split('/').next().unwrap_or(host);
    let host = host.rsplit_once(':').map(|(h, p)| if p.chars().all(|c| c.is_ascii_digit()) { h } else { host }).unwrap_or(host);
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

fn handle_http(mut stream: TcpStream, tx: &Sender<McpCall>, ctx: &egui::Context) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    let req = read_request(&stream)?;
    if !origin_allowed(req.header("origin")) {
        return respond(&mut stream, "403 Forbidden", "text/plain", "", b"Forbidden origin");
    }
    let path = req.path.split('?').next().unwrap_or("/");
    match (req.method.as_str(), path) {
        ("POST", "/mcp") | ("POST", "/") => {}
        ("GET", "/mcp") => return respond(&mut stream, "405 Method Not Allowed", "text/plain", "Allow: POST\r\n", b"Use POST"),
        ("DELETE", "/mcp") => return respond(&mut stream, "200 OK", "text/plain", "", b""),
        ("GET", "/") => {
            return respond(&mut stream, "200 OK", "text/plain", "", b"WebCraft MCP endpoint: POST JSON-RPC to /mcp\n");
        }
        _ => return respond(&mut stream, "404 Not Found", "text/plain", "", b"Not found"),
    }
    let parsed: Value = match serde_json::from_slice(&req.body) {
        Ok(v) => v,
        Err(e) => {
            let err = json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("Parse error: {e}")}});
            return respond(&mut stream, "400 Bad Request", "application/json", "", err.to_string().as_bytes());
        }
    };
    let (batch, msgs) = match parsed {
        Value::Array(a) => (true, a),
        v => (false, vec![v]),
    };
    let mut replies = Vec::new();
    for msg in msgs {
        let id = msg.get("id").cloned();
        let (rtx, rrx) = mpsc::channel();
        if tx.send(McpCall { msg, reply: rtx }).is_err() {
            return respond(&mut stream, "503 Service Unavailable", "text/plain", "", b"WebCraft is shutting down");
        }
        ctx.request_repaint();
        match rrx.recv_timeout(Duration::from_secs(60)) {
            Ok(Some(r)) => replies.push(r),
            Ok(None) => {}
            Err(_) => {
                if let Some(id) = id {
                    replies.push(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000,
                        "message": "WebCraft did not answer in time (is the window minimized?)"}}));
                }
            }
        }
    }
    let session = "Mcp-Session-Id: webcraft\r\n";
    if replies.is_empty() {
        return respond(&mut stream, "202 Accepted", "text/plain", session, b"");
    }
    let body = if batch { Value::Array(replies) } else { replies.remove(0) };
    respond(&mut stream, "200 OK", "application/json", session, body.to_string().as_bytes())
}

// ---------------------------------------------------------------------------------------------
// stdio bridge
// ---------------------------------------------------------------------------------------------

/// Reads JSON-RPC lines from stdin, forwards each to `url` and writes the answers to stdout.
pub fn run_bridge(url: &str) -> Result<(), String> {
    let rest = url.strip_prefix("http://").ok_or("the bridge URL must start with http://")?;
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/mcp"),
    };
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let id = serde_json::from_str::<Value>(&line).ok().and_then(|v| v.get("id").cloned());
        let answer = match post(hostport, path, &line) {
            Ok((202, _)) => None,
            Ok((_, body)) if !body.trim().is_empty() => Some(body),
            Ok(_) => None,
            Err(e) => id.map(|id| {
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000,
                    "message": format!("Can't reach WebCraft at {url} ({e}). Start WebCraft and switch on Tools → MCP server.")}})
                .to_string()
            }),
        };
        if let Some(a) = answer {
            let one_line = a.replace('\n', " ");
            writeln!(stdout, "{}", one_line.trim()).map_err(|e| e.to_string())?;
            stdout.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn post(hostport: &str, path: &str, body: &str) -> std::io::Result<(u16, String)> {
    let mut s = TcpStream::connect(hostport)?;
    s.set_read_timeout(Some(Duration::from_secs(90)))?;
    write!(
        s,
        "POST {path} HTTP/1.1\r\nHost: {hostport}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    let mut resp = Vec::new();
    s.read_to_end(&mut resp)?;
    let text = String::from_utf8_lossy(&resp).to_string();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    Ok((status, body.to_string()))
}

// ---------------------------------------------------------------------------------------------
// Protocol helpers
// ---------------------------------------------------------------------------------------------

pub fn result(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

pub fn error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message.into()}})
}

pub fn initialize_result(params: &Value) -> Value {
    let requested = params.get("protocolVersion").and_then(Value::as_str).unwrap_or("");
    let version = PROTOCOL_VERSIONS.iter().find(|v| **v == requested).copied().unwrap_or(PROTOCOL_VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "webcraft", "title": "WebCraft", "version": env!("CARGO_PKG_VERSION") },
        "instructions": "WebCraft is a visual HTML/CSS editor. Tools act on the pages open in the editor \
            (the active tab unless you pass `page`). Elements are addressed by `id` (the number shown by \
            get_outline/query) or by a CSS `selector`. Every edit can be undone by the user. Use get_screenshot \
            to see the rendered page and save_page to write files to disk."
    })
}

pub fn text_content(s: impl Into<String>) -> Value {
    json!({"content": [{"type": "text", "text": s.into()}]})
}

pub fn tool_error(s: impl Into<String>) -> Value {
    json!({"content": [{"type": "text", "text": s.into()}], "isError": true})
}

/// Standard base64 (for screenshots).
pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// Snippets for connecting AI clients, shown in the MCP window and the README.
pub fn claude_code_command(url: &str) -> String {
    format!("claude mcp add --transport http webcraft {url}")
}

pub fn desktop_config(url: &str) -> String {
    let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|_| "webcraft".into());
    let v = json!({ "mcpServers": { "webcraft": { "command": exe, "args": ["--mcp-bridge", url] } } });
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_reference() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn origins() {
        assert!(origin_allowed(None));
        assert!(origin_allowed(Some("http://localhost:6274")));
        assert!(origin_allowed(Some("http://127.0.0.1")));
        assert!(!origin_allowed(Some("https://evil.example")));
        assert!(!origin_allowed(Some("http://localhost.evil.example")));
        assert!(!origin_allowed(Some("null")));
    }

    #[test]
    fn http_roundtrip_and_bridge_post() {
        let ctx = egui::Context::default();
        let server = McpServer::start(ctx).unwrap();
        let port = server.port;
        // A fake UI thread answering every request.
        let t = std::thread::spawn(move || {
            for _ in 0..2 {
                loop {
                    if let Some(call) = server.try_recv() {
                        let id = call.msg.get("id").cloned();
                        let _ = call.reply.send(id.map(|id| result(id, json!({"ok": true}))));
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        });
        let (status, body) = post(&format!("127.0.0.1:{port}"), "/mcp", r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#).unwrap();
        assert_eq!(status, 200);
        assert!(body.contains("\"id\":7"), "{body}");
        let (status, _) = post(&format!("127.0.0.1:{port}"), "/mcp", r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).unwrap();
        assert_eq!(status, 202);
        t.join().unwrap();
    }
}
