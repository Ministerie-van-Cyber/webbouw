//! A tiny live-preview web server (std only).
//!
//! It serves the page that is being edited (straight from memory) plus all files of the site
//! folder. An injected script reloads the browser when the page changes, keeps the scroll
//! position, outlines the element selected in the editor and lets you click elements in the
//! browser to select them in WebCraft.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

#[derive(Default)]
struct Shared {
    html: String,
    revision: u64,
    selected: Option<u32>,
    root: Option<PathBuf>,
    /// URL path of the page, e.g. `/index.html`.
    page_path: String,
    /// In-memory versions of modified stylesheets, keyed by URL path.
    overrides: HashMap<String, String>,
    clicked: Option<u32>,
}

pub struct PreviewServer {
    shared: Arc<(Mutex<Shared>, Condvar)>,
    pub port: u16,
}

const SCRIPT: &str = r#"<script>
(function () {
  var REV = __REV__, SEL = __SEL__;
  var on = sessionStorage.getItem('wc-select') !== 'off';
  try { var y = sessionStorage.getItem('wc-scroll'); if (y) window.scrollTo(0, +y); } catch (e) {}
  var box = document.createElement('div');
  box.style.cssText = 'position:absolute;pointer-events:none;border:2px solid #4c7dff;z-index:2147483646;display:none;box-sizing:border-box';
  var pill = document.createElement('div');
  pill.style.cssText = 'position:fixed;right:12px;bottom:12px;z-index:2147483647;font:12px system-ui,sans-serif;background:#1f2430;color:#fff;padding:6px 10px;border-radius:14px;cursor:pointer;opacity:.85;user-select:none';
  function label() { pill.textContent = 'WebCraft · click to select: ' + (on ? 'on' : 'off'); }
  label();
  pill.onclick = function (e) { e.stopPropagation(); on = !on; sessionStorage.setItem('wc-select', on ? 'on' : 'off'); label(); };
  function outline(id) {
    var el = id == null ? null : document.querySelector('[data-wc-id="' + id + '"]');
    if (!el) { box.style.display = 'none'; return; }
    var r = el.getBoundingClientRect();
    box.style.display = 'block';
    box.style.left = (r.left + window.scrollX) + 'px'; box.style.top = (r.top + window.scrollY) + 'px';
    box.style.width = r.width + 'px'; box.style.height = r.height + 'px';
  }
  window.addEventListener('load', function () { document.body.appendChild(box); document.body.appendChild(pill); outline(SEL); });
  window.addEventListener('resize', function () { outline(SEL); });
  document.addEventListener('click', function (e) {
    if (!on || e.target === pill) return;
    var el = e.target.closest('[data-wc-id]');
    if (!el) return;
    e.preventDefault(); e.stopPropagation();
    SEL = el.getAttribute('data-wc-id'); outline(SEL);
    fetch('/__wc/select?id=' + SEL);
  }, true);
  function poll() {
    fetch('/__wc/poll?rev=' + REV + '&sel=' + SEL).then(function (r) { return r.text(); }).then(function (t) {
      var p = t.trim().split(' ');
      if (p[0] !== String(REV)) { sessionStorage.setItem('wc-scroll', String(window.scrollY)); location.reload(); return; }
      SEL = p[1] === '-' ? null : p[1]; outline(SEL); poll();
    }).catch(function () { setTimeout(poll, 1500); });
  }
  poll();
})();
</script>"#;

impl PreviewServer {
    pub fn start() -> std::io::Result<Self> {
        let listener = (8765..8800)
            .find_map(|p| TcpListener::bind(("127.0.0.1", p)).ok())
            .map_or_else(|| TcpListener::bind(("127.0.0.1", 0)), Ok)?;
        let port = listener.local_addr()?.port();
        let shared: Arc<(Mutex<Shared>, Condvar)> = Arc::new((Mutex::new(Shared { page_path: "/index.html".into(), ..Default::default() }), Condvar::new()));
        let s2 = shared.clone();
        std::thread::Builder::new().name("webcraft-preview".into()).spawn(move || {
            for stream in listener.incoming().flatten() {
                let s = s2.clone();
                std::thread::spawn(move || {
                    let _ = handle(stream, &s);
                });
            }
        })?;
        Ok(Self { shared, port })
    }

    pub fn url(&self) -> String {
        let path = self.shared.0.lock().unwrap().page_path.clone();
        format!("http://127.0.0.1:{}{}", self.port, path)
    }

    /// Publishes a new version of the page. `html` must be written with `annotate_ids`.
    pub fn update(&self, html: String, revision: u64, root: Option<PathBuf>, page_path: String, overrides: HashMap<String, String>) {
        let (lock, cv) = &*self.shared;
        let mut s = lock.lock().unwrap();
        s.html = html;
        s.revision = revision;
        s.root = root;
        s.page_path = page_path;
        s.overrides = overrides;
        cv.notify_all();
    }

    pub fn set_selected(&self, id: Option<u32>) {
        let (lock, cv) = &*self.shared;
        let mut s = lock.lock().unwrap();
        if s.selected != id {
            s.selected = id;
            cv.notify_all();
        }
    }

    /// An element id clicked in the browser since the last call.
    pub fn take_clicked(&self) -> Option<u32> {
        self.shared.0.lock().unwrap().clicked.take()
    }
}

fn respond(stream: &mut TcpStream, status: &str, ctype: &str, body: &[u8]) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    stream.flush()
}

fn query_param<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    query.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == name).then_some(v)
    })
}

fn handle(mut stream: TcpStream, shared: &Arc<(Mutex<Shared>, Condvar)>) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    // Drain headers.
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    if method != "GET" && method != "HEAD" {
        return respond(&mut stream, "405 Method Not Allowed", "text/plain", b"");
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let path = percent_decode(path);
    let (lock, cv) = &**shared;

    if path == "/__wc/poll" {
        let rev: u64 = query_param(query, "rev").and_then(|r| r.parse().ok()).unwrap_or(0);
        let sel = query_param(query, "sel").unwrap_or("null").to_string();
        let guard = lock.lock().unwrap();
        let sel_str = |s: &Shared| s.selected.map_or("-".to_string(), |v| v.to_string());
        let (guard, _) = cv
            .wait_timeout_while(guard, Duration::from_secs(25), |s| {
                s.revision == rev && (sel_str(s) == sel || (sel == "null" && s.selected.is_none()))
            })
            .unwrap();
        let body = format!("{} {}", guard.revision, sel_str(&guard));
        drop(guard);
        return respond(&mut stream, "200 OK", "text/plain", body.as_bytes());
    }
    if path == "/__wc/select" {
        if let Some(id) = query_param(query, "id").and_then(|v| v.parse().ok()) {
            let mut s = lock.lock().unwrap();
            s.clicked = Some(id);
            s.selected = Some(id);
        }
        return respond(&mut stream, "204 No Content", "text/plain", b"");
    }

    let (html, page_path, root, override_body) = {
        let s = lock.lock().unwrap();
        let page = if path == "/" || path == s.page_path {
            let sel = s.selected.map_or("null".to_string(), |v| v.to_string());
            let script = SCRIPT.replace("__REV__", &s.revision.to_string()).replace("__SEL__", &sel);
            let mut html = s.html.clone();
            match html.rfind("</body>") {
                Some(i) => html.insert_str(i, &script),
                None => html.push_str(&script),
            }
            Some(html)
        } else {
            None
        };
        (page, s.page_path.clone(), s.root.clone(), s.overrides.get(&path).cloned())
    };
    let _ = page_path;
    if let Some(html) = html {
        return respond(&mut stream, "200 OK", "text/html; charset=utf-8", html.as_bytes());
    }
    if let Some(css) = override_body {
        return respond(&mut stream, "200 OK", content_type(&path), css.as_bytes());
    }
    let Some(root) = root else {
        return respond(&mut stream, "404 Not Found", "text/plain", b"not found");
    };
    match safe_join(&root, &path) {
        Some(file) if file.is_file() => {
            let mut buf = Vec::new();
            std::fs::File::open(&file)?.read_to_end(&mut buf)?;
            respond(&mut stream, "200 OK", content_type(&path), &buf)
        }
        _ => respond(&mut stream, "404 Not Found", "text/plain", b"not found"),
    }
}

/// Joins a URL path to the root, refusing anything that escapes it.
fn safe_join(root: &Path, url_path: &str) -> Option<PathBuf> {
    let mut out = root.to_path_buf();
    for part in url_path.split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            p if p.contains('\\') || p.contains(':') => return None,
            p => out.push(p),
        }
    }
    let canon_root = root.canonicalize().ok()?;
    let canon = out.canonicalize().ok()?;
    canon.starts_with(&canon_root).then_some(canon)
}

fn content_type(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Opens a URL in the default browser.
pub fn open_in_browser(url: &str) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    r.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(port: u16, path: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    #[test]
    fn serves_page_and_files() {
        let dir = std::env::temp_dir().join(format!("wc-preview-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.css"), "body{}").unwrap();
        let srv = PreviewServer::start().unwrap();
        srv.update("<html><body><p data-wc-id=\"3\">hi</p></body></html>".into(), 7, Some(dir.clone()), "/index.html".into(), HashMap::new());
        let page = get(srv.port, "/");
        assert!(page.contains("200 OK"));
        assert!(page.contains("var REV = 7"));
        assert!(get(srv.port, "/a.css").contains("body{}"));
        assert!(get(srv.port, "/../etc/passwd").contains("404"));
        assert!(get(srv.port, "/__wc/poll?rev=6&sel=null").ends_with("7 -"));
        get(srv.port, "/__wc/select?id=3");
        assert_eq!(srv.take_clicked(), Some(3));
        std::fs::remove_dir_all(dir).ok();
    }
}
