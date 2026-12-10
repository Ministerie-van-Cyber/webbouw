//! Exporting the site (to a folder or a ZIP file) and publishing it to a web host over FTPS,
//! SFTP or plain FTP.
//!
//! Uploads survive a flaky connection: a dropped connection is rebuilt a few times and the
//! upload resumes where it stopped. When the server stays unreachable, the files that were not
//! uploaded yet are kept in a local upload queue, and WebCraft offers to push them later (also
//! after a restart).

use std::collections::{HashMap, HashSet};
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use egui::{Color32, RichText};
use serde::{Deserialize, Serialize};
use webcraft_core::export::{self, Collected, ExportFile};

use crate::app::WebCraftApp;

/// FTP settings of one site (stored with the app settings; never the password).
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct FtpProfile {
    pub host: String,
    pub port: u16,
    pub user: String,
    /// Folder on the server, e.g. `/public_html`.
    pub remote_dir: String,
    /// Explicit FTPS (AUTH TLS). Plain FTP sends the password unencrypted.
    pub secure: bool,
    /// SFTP (over SSH) instead of FTP.
    pub sftp: bool,
    /// SFTP: private key file (optional); the password then unlocks an encrypted key.
    pub key_file: String,
    pub only_changed: bool,
    pub remember_password: bool,
}

impl Default for FtpProfile {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: 21,
            user: String::new(),
            remote_dir: "/".into(),
            secure: true,
            sftp: false,
            key_file: String::new(),
            only_changed: true,
            remember_password: false,
        }
    }
}

impl FtpProfile {
    pub fn protocol(&self) -> &'static str {
        match (self.sftp, self.secure) {
            (true, _) => "SFTP",
            (false, true) => "FTPS",
            (false, false) => "FTP",
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct PublishSettings {
    /// Per site folder.
    pub profiles: HashMap<String, FtpProfile>,
    pub clean: bool,
}

impl Default for PublishSettings {
    fn default() -> Self {
        Self { profiles: HashMap::new(), clean: true }
    }
}

enum Msg {
    Progress { done: usize, total: usize, file: String },
    Log(String),
    Status(String),
    Finished(Outcome),
}

/// How an upload ended. `state` always holds the hashes of what is on the server now.
pub enum Outcome {
    Done { uploaded: usize, state: HashMap<String, u64> },
    /// A problem retrying won't fix (login, permissions, cancelled).
    Failed { error: String, state: HashMap<String, u64> },
    /// The connection could not be rebuilt; `remaining` were not uploaded.
    Interrupted { error: String, state: HashMap<String, u64>, remaining: Vec<ExportFile> },
    /// SFTP server seen for the first time: the user must confirm its fingerprint.
    UnknownHost { fingerprint: String, state: HashMap<String, u64> },
}

/// The upload that is running.
struct Job {
    /// Set when pushing an entry of the upload queue.
    queue_id: Option<String>,
    site_key: String,
    state_key: String,
    profile: FtpProfile,
}

/// An interrupted upload, kept on disk until it is pushed or discarded.
#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct QueueEntry {
    pub id: String,
    pub site_key: String,
    pub state_key: String,
    pub profile: FtpProfile,
    /// Unix time when the files were saved.
    pub saved: u64,
    pub error: String,
    /// Site-relative paths of the files waiting in the cache folder.
    pub files: Vec<String>,
}

#[derive(Default)]
pub struct PublishState {
    pub open: bool,
    pub settings: PublishSettings,
    profile: FtpProfile,
    password: String,
    rx: Option<Receiver<Msg>>,
    cancel: Option<Arc<AtomicBool>>,
    progress: (usize, usize, String),
    log: Vec<String>,
    /// Hash of each file at the last successful upload, per site and host.
    uploaded: HashMap<String, HashMap<String, u64>>,
    site_key: String,
    job: Option<Job>,
    /// Interrupted uploads waiting to be pushed.
    pub queue: Vec<QueueEntry>,
    pub queue_open: bool,
    /// Shown at the top of the queue window (e.g. right after an interruption).
    queue_notice: Option<String>,
    queue_passwords: HashMap<String, String>,
    /// SFTP fingerprint waiting for confirmation, and the queue entry to retry (if any).
    confirm_host: Option<(FtpProfile, String, Option<String>)>,
}

// ---------------------------------------------------------------------------------------------
// Files in the app's settings folder (owner-only)

fn data_file(name: &str) -> Option<PathBuf> {
    eframe::storage_dir("webcraft").map(|d| d.join(name))
}

pub(crate) fn read_json<T: for<'de> Deserialize<'de> + Default>(name: &str) -> T {
    data_file(name).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Writes a JSON file only the user can read.
pub(crate) fn write_private_json<T: Serialize>(name: &str, value: &T) -> io::Result<()> {
    let Some(path) = data_file(name) else { return Ok(()) };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(value).unwrap_or_default();
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(&path)?.write_all(text.as_bytes())
}

const PASSWORDS: &str = "publish-passwords.json";
const UPLOADED: &str = "publish-state.json";
const QUEUE: &str = "upload-queue.json";
const QUEUE_DIR: &str = "upload-queue";

fn hash(data: &[u8]) -> u64 {
    // FNV-1a: enough to notice changed files.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in data {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h ^ data.len() as u64
}

// ---------------------------------------------------------------------------------------------
// Remote file systems

#[derive(Debug)]
pub enum RemoteError {
    /// Connection trouble: reconnecting may help.
    Retry(String),
    /// Reconnecting won't help (login, permissions, server refuses).
    Fatal(String),
    /// SFTP server with an unknown host key (its fingerprint).
    UnknownHost(String),
}

impl RemoteError {
    pub fn retry(s: impl Into<String>) -> Self {
        RemoteError::Retry(s.into())
    }
    pub fn fatal(s: impl Into<String>) -> Self {
        RemoteError::Fatal(s.into())
    }
}

impl std::fmt::Display for RemoteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RemoteError::Retry(s) | RemoteError::Fatal(s) => f.write_str(s),
            RemoteError::UnknownHost(fp) => write!(f, "Unknown server key {fp}"),
        }
    }
}

/// What publishing needs from a server.
pub trait RemoteFs {
    /// Creates a folder; an existing folder is fine.
    fn mkdir(&mut self, path: &str) -> Result<(), RemoteError>;
    /// Writes a file, replacing it as a whole.
    fn put(&mut self, path: &str, data: &[u8]) -> Result<(), RemoteError>;
    fn quit(self: Box<Self>);
}

/// FTP errors: 4xx replies and broken connections are worth a retry, 5xx replies are not.
fn classify_ftp(msg: String) -> RemoteError {
    let code = msg.rsplit("→ ").next().unwrap_or(&msg).trim_start();
    let fatal = msg.contains("Login failed") || msg.contains("does not offer") || (code.len() >= 3 && code.starts_with('5') && code[..3].chars().all(|c| c.is_ascii_digit()));
    if fatal {
        RemoteError::Fatal(msg)
    } else {
        RemoteError::Retry(msg)
    }
}

fn connect_remote(p: &FtpProfile, password: &str, tls: Option<Arc<rustls::ClientConfig>>) -> Result<Box<dyn RemoteFs>, RemoteError> {
    if p.sftp {
        Ok(Box::new(crate::sftp::Sftp::connect(&p.host, p.port, p.user.trim(), password, &p.key_file)?))
    } else {
        Ok(Box::new(Ftp::connect(p.host.trim(), p.port, p.user.trim(), password, if p.secure { tls } else { None }).map_err(classify_ftp)?))
    }
}

// ---------------------------------------------------------------------------------------------
// FTP client

enum Conn {
    Plain(TcpStream),
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
}

impl Read for Conn {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Conn::Plain(s) => s.read(buf),
            Conn::Tls(s) => s.read(buf),
        }
    }
}

impl Write for Conn {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Conn::Plain(s) => s.write(buf),
            Conn::Tls(s) => s.write(buf),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Conn::Plain(s) => s.flush(),
            Conn::Tls(s) => s.flush(),
        }
    }
}

impl Conn {
    fn close(self) -> io::Result<()> {
        match self {
            Conn::Plain(s) => s.shutdown(std::net::Shutdown::Both),
            Conn::Tls(mut s) => {
                s.conn.send_close_notify();
                s.flush()?;
                s.sock.shutdown(std::net::Shutdown::Write)
            }
        }
    }
}

pub struct Ftp {
    ctrl: Option<Conn>,
    tls: Option<(Arc<rustls::ClientConfig>, rustls::pki_types::ServerName<'static>)>,
    host_ip: std::net::IpAddr,
}

const TIMEOUT: Duration = Duration::from_secs(30);

fn tls_config() -> Result<Arc<rustls::ClientConfig>, String> {
    use rustls_platform_verifier::BuilderVerifierExt;
    // ring, like the HTTP client: no C/CMake build tooling needed.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_platform_verifier()
        .map_err(|e| e.to_string())?
        .with_no_client_auth();
    Ok(Arc::new(cfg))
}

impl Ftp {
    /// Connects and logs in. With `tls` the control and data connections are encrypted.
    pub fn connect(host: &str, port: u16, user: &str, password: &str, tls: Option<Arc<rustls::ClientConfig>>) -> Result<Ftp, String> {
        let addr = (host, port).to_socket_addrs().map_err(|e| format!("Can't find {host}: {e}"))?.next().ok_or_else(|| format!("Can't find {host}"))?;
        let sock = TcpStream::connect_timeout(&addr, TIMEOUT).map_err(|e| format!("Can't connect to {host}:{port}: {e}"))?;
        sock.set_read_timeout(Some(TIMEOUT)).ok();
        sock.set_write_timeout(Some(TIMEOUT)).ok();
        let mut ftp = Ftp { ctrl: Some(Conn::Plain(sock)), tls: None, host_ip: addr.ip() };
        ftp.expect(&[220])?;
        if let Some(cfg) = tls {
            ftp.cmd("AUTH TLS", &[234]).map_err(|e| format!("The server does not offer a secure connection (FTPS): {e}"))?;
            let name = rustls::pki_types::ServerName::try_from(host.to_string()).map_err(|e| e.to_string())?;
            let Some(Conn::Plain(sock)) = ftp.ctrl.take() else { unreachable!() };
            let conn = rustls::ClientConnection::new(cfg.clone(), name.clone()).map_err(|e| e.to_string())?;
            ftp.ctrl = Some(Conn::Tls(Box::new(rustls::StreamOwned::new(conn, sock))));
            ftp.tls = Some((cfg, name));
        }
        match ftp.cmd(&format!("USER {user}"), &[230, 331])? {
            331 => {
                ftp.cmd(&format!("PASS {password}"), &[230, 202]).map_err(|e| format!("Login failed: {e}"))?;
            }
            _ => {}
        }
        if ftp.tls.is_some() {
            ftp.cmd("PBSZ 0", &[200])?;
            ftp.cmd("PROT P", &[200])?;
        }
        ftp.cmd("TYPE I", &[200])?;
        Ok(ftp)
    }

    fn ctrl(&mut self) -> &mut Conn {
        self.ctrl.as_mut().expect("connected")
    }

    /// Reads one (possibly multi-line) reply.
    fn reply(&mut self) -> Result<(u16, String), String> {
        let mut text = String::new();
        let mut first_code: Option<String> = None;
        loop {
            let mut line = Vec::new();
            let mut b = [0u8; 1];
            loop {
                match self.ctrl().read(&mut b) {
                    Ok(0) => return Err("The server closed the connection".into()),
                    Ok(_) => {
                        if b[0] == b'\n' {
                            break;
                        }
                        line.push(b[0]);
                    }
                    Err(e) => return Err(format!("Connection error: {e}")),
                }
            }
            let line = String::from_utf8_lossy(&line).trim_end_matches('\r').to_string();
            text.push_str(&line);
            text.push('\n');
            let code = line.get(..3).unwrap_or("").to_string();
            match &first_code {
                None => {
                    if line.as_bytes().get(3) == Some(&b'-') {
                        first_code = Some(code);
                        continue;
                    }
                    return Ok((code.parse().unwrap_or(0), text.trim_end().to_string()));
                }
                Some(c) if *c == code && line.as_bytes().get(3) == Some(&b' ') => {
                    return Ok((code.parse().unwrap_or(0), text.trim_end().to_string()));
                }
                Some(_) => {}
            }
        }
    }

    fn expect(&mut self, ok: &[u16]) -> Result<u16, String> {
        let (code, text) = self.reply()?;
        if ok.contains(&code) {
            Ok(code)
        } else {
            Err(text)
        }
    }

    fn cmd(&mut self, line: &str, ok: &[u16]) -> Result<u16, String> {
        let c = self.ctrl();
        c.write_all(format!("{line}\r\n").as_bytes()).and_then(|_| c.flush()).map_err(|e| format!("Connection error: {e}"))?;
        self.expect(ok).map_err(|e| if line.starts_with("PASS") { e } else { format!("{} → {e}", line.split(' ').next().unwrap_or(line)) })
    }

    /// Opens a passive data connection.
    fn data(&mut self) -> Result<Conn, String> {
        let c = self.ctrl();
        c.write_all(b"PASV\r\n").map_err(|e| e.to_string())?;
        let (code, text) = self.reply()?;
        let port = if code == 227 {
            let nums: Vec<u16> = text
                .split(|ch: char| !ch.is_ascii_digit())
                .filter(|s| !s.is_empty())
                .skip(1)
                .filter_map(|s| s.parse().ok())
                .collect();
            if nums.len() < 6 {
                return Err(format!("Odd PASV reply: {text}"));
            }
            nums[4] * 256 + nums[5]
        } else {
            // IPv6 or PASV refused: extended passive mode.
            let c = self.ctrl();
            c.write_all(b"EPSV\r\n").map_err(|e| e.to_string())?;
            let (code, text) = self.reply()?;
            if code != 229 {
                return Err(format!("Passive mode refused: {text}"));
            }
            text.split('|').filter_map(|s| s.parse::<u16>().ok()).next().ok_or_else(|| format!("Odd EPSV reply: {text}"))?
        };
        // Connect to the address we already use: servers behind NAT often report a private one.
        let sock = TcpStream::connect_timeout(&(self.host_ip, port).into(), TIMEOUT).map_err(|e| format!("Data connection failed: {e}"))?;
        sock.set_read_timeout(Some(TIMEOUT)).ok();
        sock.set_write_timeout(Some(TIMEOUT)).ok();
        Ok(match &self.tls {
            Some((cfg, name)) => {
                let conn = rustls::ClientConnection::new(cfg.clone(), name.clone()).map_err(|e| e.to_string())?;
                Conn::Tls(Box::new(rustls::StreamOwned::new(conn, sock)))
            }
            None => Conn::Plain(sock),
        })
    }

    /// Creates a folder; an existing folder is fine.
    pub fn mkdir(&mut self, path: &str) -> Result<(), String> {
        match self.cmd(&format!("MKD {path}"), &[257]) {
            Ok(_) => Ok(()),
            Err(e) if e.contains("550") || e.contains("521") => Ok(()),
            Err(e) => Err(e),
        }
    }

    pub fn put(&mut self, path: &str, data: &[u8]) -> Result<(), String> {
        let mut d = self.data()?;
        self.cmd(&format!("STOR {path}"), &[125, 150])?;
        let r = d.write_all(data).and_then(|_| d.flush());
        let closed = d.close();
        r.map_err(|e| format!("Upload of {path} failed: Connection error: {e}"))?;
        closed.map_err(|e| format!("Upload of {path} failed: Connection error: {e}"))?;
        self.expect(&[226, 250]).map(|_| ()).map_err(|e| format!("Upload of {path} failed → {e}"))
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<(), String> {
        self.cmd(&format!("RNFR {from}"), &[350])?;
        self.cmd(&format!("RNTO {to}"), &[250]).map(|_| ())
    }

    /// Uploads to a temporary name and renames it into place, so visitors never get half a file.
    /// Servers that can't rename get a direct upload.
    pub fn put_atomic(&mut self, path: &str, data: &[u8]) -> Result<(), String> {
        let tmp = format!("{path}.wc-upload");
        self.put(&tmp, data)?;
        let renamed = self.rename(&tmp, path).or_else(|e| {
            if matches!(classify_ftp(e.clone()), RemoteError::Retry(_)) {
                return Err(e);
            }
            // Some servers won't rename over an existing file.
            let _ = self.cmd(&format!("DELE {path}"), &[250]);
            self.rename(&tmp, path)
        });
        match renamed {
            Ok(()) => Ok(()),
            Err(e) if matches!(classify_ftp(e.clone()), RemoteError::Retry(_)) => Err(e),
            Err(_) => {
                let _ = self.cmd(&format!("DELE {tmp}"), &[250]);
                self.put(path, data)
            }
        }
    }

    pub fn quit(mut self) {
        let _ = self.cmd("QUIT", &[221]);
    }
}

impl RemoteFs for Ftp {
    fn mkdir(&mut self, path: &str) -> Result<(), RemoteError> {
        Ftp::mkdir(self, path).map_err(classify_ftp)
    }
    fn put(&mut self, path: &str, data: &[u8]) -> Result<(), RemoteError> {
        self.put_atomic(path, data).map_err(classify_ftp)
    }
    fn quit(self: Box<Self>) {
        Ftp::quit(*self)
    }
}

/// Path on the server; an empty folder means the login folder.
fn remote_path(dir: &str, rel: &str) -> String {
    let dir = dir.trim();
    let d = dir.trim_end_matches('/');
    if d.is_empty() && dir.starts_with('/') {
        format!("/{rel}")
    } else if d.is_empty() {
        rel.to_string()
    } else {
        format!("{d}/{rel}")
    }
}

/// The target folder and its parents ("www/site" → "www", "www/site"); none for the login folder.
fn root_dirs(dir: &str) -> Vec<String> {
    let dir = dir.trim();
    let abs = dir.starts_with('/');
    let parts: Vec<&str> = dir.split('/').filter(|s| !s.is_empty() && *s != ".").collect();
    (1..=parts.len()).map(|n| format!("{}{}", if abs { "/" } else { "" }, parts[..n].join("/"))).collect()
}

/// Seconds to wait before each reconnect attempt.
const RECONNECT_DELAYS: &[u64] = &[2, 5, 10, 20];

/// Waits, but stops early when cancelled. Returns false when cancelled.
fn wait(secs: u64, cancel: &AtomicBool) -> bool {
    let steps = secs * 10;
    for _ in 0..steps {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    !cancel.load(Ordering::Relaxed)
}

/// Uploads `todo`, reconnecting when the connection drops. `state` holds the hashes of what is
/// already on the server and is updated per uploaded file.
fn upload(
    p: &FtpProfile,
    password: &str,
    todo: Vec<ExportFile>,
    mut state: HashMap<String, u64>,
    cancel: &AtomicBool,
    tx: &Sender<Msg>,
    tls: Option<Arc<rustls::ClientConfig>>,
    delays: &[u64],
) -> Outcome {
    let log = |s: String| {
        let _ = tx.send(Msg::Log(s));
    };
    if todo.is_empty() {
        log("Everything is up to date".into());
        return Outcome::Done { uploaded: 0, state };
    }
    let mut conn: Option<Box<dyn RemoteFs>> = None;
    let mut made: HashSet<String> = HashSet::new();
    let mut failures = 0usize;
    let mut i = 0;
    let mut last_error = String::new();
    while i < todo.len() {
        if cancel.load(Ordering::Relaxed) {
            if let Some(c) = conn.take() {
                c.quit();
            }
            return Outcome::Failed { error: "Cancelled".into(), state };
        }
        if conn.is_none() {
            if failures > 0 {
                let Some(&secs) = delays.get(failures - 1) else {
                    return Outcome::Interrupted { error: last_error, state, remaining: todo[i..].to_vec() };
                };
                let msg = format!("Reconnecting in {secs} s (attempt {failures} of {})…", delays.len());
                log(msg.clone());
                let _ = tx.send(Msg::Status(format!("Connection lost – {msg}")));
                if !wait(secs, cancel) {
                    return Outcome::Failed { error: "Cancelled".into(), state };
                }
            }
            log(format!("Connecting to {} ({})…", p.host.trim(), p.protocol()));
            match connect_remote(p, password, tls.clone()) {
                Ok(c) => {
                    log(if p.protocol() == "FTP" { "Logged in".into() } else { "Logged in (encrypted)".into() });
                    if failures > 0 {
                        let _ = tx.send(Msg::Status("Connection restored – uploading".into()));
                    }
                    conn = Some(c);
                }
                Err(RemoteError::Retry(e)) => {
                    log(e.clone());
                    last_error = e;
                    failures += 1;
                    continue;
                }
                Err(RemoteError::Fatal(e)) => return Outcome::Failed { error: e, state },
                Err(RemoteError::UnknownHost(fingerprint)) => return Outcome::UnknownHost { fingerprint, state },
            }
        }
        let f = &todo[i];
        let _ = tx.send(Msg::Progress { done: i, total: todo.len(), file: f.rel.clone() });
        let c = conn.as_mut().expect("connected");
        let mut result = Ok(());
        // Folders first, outermost first: the target folder itself, then the file's folders.
        let mut dirs = root_dirs(&p.remote_dir);
        let parts: Vec<&str> = f.rel.split('/').collect();
        dirs.extend((1..parts.len()).map(|n| remote_path(&p.remote_dir, &parts[..n].join("/"))));
        for dir in dirs {
            if !made.contains(&dir) {
                result = c.mkdir(&dir);
                if result.is_err() {
                    break;
                }
                made.insert(dir);
            }
        }
        if result.is_ok() {
            result = c.put(&remote_path(&p.remote_dir, &f.rel), &f.data);
        }
        match result {
            Ok(()) => {
                state.insert(f.rel.clone(), hash(&f.data));
                i += 1;
                failures = 0;
            }
            Err(RemoteError::Retry(e)) => {
                log(format!("Connection lost: {e}"));
                last_error = e;
                conn = None; // dropped without a goodbye: the connection is gone anyway
                failures += 1;
            }
            Err(e) => {
                if let Some(c) = conn.take() {
                    c.quit();
                }
                return Outcome::Failed { error: e.to_string(), state };
            }
        }
    }
    let _ = tx.send(Msg::Progress { done: todo.len(), total: todo.len(), file: String::new() });
    if let Some(c) = conn.take() {
        c.quit();
    }
    Outcome::Done { uploaded: todo.len(), state }
}

// ---------------------------------------------------------------------------------------------
// Upload queue (interrupted uploads, kept on disk)

fn queue_dir(id: &str) -> Option<PathBuf> {
    data_file(QUEUE_DIR).map(|d| d.join(id))
}

pub fn load_queue() -> Vec<QueueEntry> {
    read_json(QUEUE)
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// "5 minutes ago", "yesterday", …
pub fn ago(t: u64) -> String {
    let d = now_secs().saturating_sub(t);
    match d {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", d / 60),
        3600..=86_399 => format!("{} h ago", d / 3600),
        86_400..=172_799 => "yesterday".into(),
        _ => format!("{} days ago", d / 86_400),
    }
}

/// Safe relative path inside the cache folder (no `..`, no absolute paths).
fn cache_path(dir: &Path, rel: &str) -> Option<PathBuf> {
    let p = Path::new(rel);
    if p.is_absolute() || p.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return None;
    }
    Some(dir.join(p))
}

impl PublishState {
    fn save_queue(&mut self) {
        if let Err(e) = write_private_json(QUEUE, &self.queue) {
            self.log.push(format!("Could not save the upload queue: {e}"));
        }
    }

    /// Keeps files that were not uploaded in the local queue. Returns the folder they are in.
    fn enqueue(&mut self, job: &Job, remaining: &[ExportFile], error: &str) -> Result<PathBuf, String> {
        // One entry per site and server: a newer interruption updates it.
        let idx = match &job.queue_id {
            Some(id) => self.queue.iter().position(|q| q.id == *id),
            None => self.queue.iter().position(|q| q.state_key == job.state_key),
        };
        let idx = match idx {
            Some(i) => i,
            None => {
                self.queue.push(QueueEntry {
                    id: format!("{}-{}", now_secs(), self.queue.len()),
                    site_key: job.site_key.clone(),
                    state_key: job.state_key.clone(),
                    ..Default::default()
                });
                self.queue.len() - 1
            }
        };
        let dir = queue_dir(&self.queue[idx].id).ok_or("No folder for WebCraft's data")?;
        for f in remaining {
            let path = cache_path(&dir, &f.rel).ok_or_else(|| format!("Odd file name {}", f.rel))?;
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(&path, &f.data).map_err(|e| format!("Could not save {}: {e}", f.rel))?;
        }
        let e = &mut self.queue[idx];
        e.profile = job.profile.clone();
        e.saved = now_secs();
        e.error = error.to_string();
        let keep: HashSet<&str> = remaining.iter().map(|f| f.rel.as_str()).collect();
        if job.queue_id.is_some() {
            // Pushing the queue: what was uploaded leaves it.
            let gone: Vec<String> = e.files.iter().filter(|r| !keep.contains(r.as_str())).cloned().collect();
            for r in gone {
                if let Some(p) = cache_path(&dir, &r) {
                    let _ = std::fs::remove_file(p);
                }
            }
            e.files.retain(|r| keep.contains(r.as_str()));
        } else {
            for f in remaining {
                if !e.files.contains(&f.rel) {
                    e.files.push(f.rel.clone());
                }
            }
        }
        self.save_queue();
        Ok(dir)
    }

    fn remove_queue_entry(&mut self, id: &str) {
        if let Some(dir) = queue_dir(id) {
            // Only ever our own cache folder.
            if dir.exists() {
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
        self.queue.retain(|q| q.id != id);
        self.save_queue();
    }

    fn queued_files(&self, e: &QueueEntry) -> (Vec<ExportFile>, Vec<String>) {
        let mut files = Vec::new();
        let mut missing = Vec::new();
        let dir = queue_dir(&e.id);
        for rel in &e.files {
            match dir.as_ref().and_then(|d| cache_path(d, rel)).and_then(|p| std::fs::read(p).ok()) {
                Some(data) => files.push(ExportFile { rel: rel.clone(), data }),
                None => missing.push(rel.clone()),
            }
        }
        (files, missing)
    }
}

// ---------------------------------------------------------------------------------------------
// UI

impl PublishState {
    pub fn new(settings: PublishSettings) -> Self {
        let queue = load_queue();
        // Offer interrupted uploads right after start.
        let queue_open = !queue.is_empty();
        Self { settings, queue, queue_open, ..Default::default() }
    }
}

impl WebCraftApp {
    pub fn open_publish(&mut self) {
        let site = self.export_root();
        self.publish.site_key = site.as_ref().map(|s| s.display().to_string()).unwrap_or_default();
        self.publish.profile = self.publish.settings.profiles.get(&self.publish.site_key).cloned().unwrap_or_default();
        if self.publish.profile.remember_password {
            let pw: HashMap<String, String> = read_json(PASSWORDS);
            self.publish.password = pw.get(&self.publish.site_key).cloned().unwrap_or_default();
        }
        if self.publish.uploaded.is_empty() {
            self.publish.uploaded = read_json(UPLOADED);
        }
        self.publish.open = true;
    }

    /// The folder that is exported: the open site folder, or else the page's folder.
    fn export_root(&self) -> Option<PathBuf> {
        self.project_root.clone().or_else(|| self.pages.get(self.active).and_then(|p| p.page.base_dir()))
    }

    fn collect_export(&mut self) -> Result<Collected, String> {
        if self.pages.iter().any(|p| p.page.dirty || p.page.externals.iter().any(|e| e.dirty)) {
            self.save_all();
        }
        let clean = self.publish.settings.clean;
        match &self.project_root {
            Some(root) => export::collect_site(root, clean).map_err(|e| format!("Could not read the site: {e}")),
            None => {
                let page = self.pages.get(self.active).and_then(|p| p.page.path.clone()).ok_or("Save the page first")?;
                let root = page.parent().map(Path::to_path_buf).unwrap_or_default();
                Ok(export::collect_page(&root, &page, clean))
            }
        }
    }

    fn export_to_folder(&mut self) {
        let Some(dest) = rfd::FileDialog::new().set_title("Export the site to a folder").pick_folder() else { return };
        if let Some(root) = self.export_root() {
            if dest.starts_with(&root) {
                self.set_status("Pick a folder outside the site folder");
                return;
            }
        }
        match self.collect_export() {
            Ok(c) => match export::write_folder(&c.files, &dest) {
                Ok(n) => {
                    self.publish.log = c.warnings.clone();
                    self.publish.log.push(format!("Exported {n} files ({}) to {}", size_text(c.total_bytes()), dest.display()));
                    self.set_status(format!("Exported {n} files to {}", dest.display()));
                }
                Err(e) => self.set_status(format!("Export failed: {e}")),
            },
            Err(e) => self.set_status(e),
        }
    }

    fn export_zip(&mut self) {
        let name = self.export_root().and_then(|r| r.file_name().map(|n| format!("{}.zip", n.to_string_lossy()))).unwrap_or_else(|| "site.zip".into());
        let Some(dest) = rfd::FileDialog::new().set_title("Export the site as ZIP").add_filter("ZIP", &["zip"]).set_file_name(name).save_file() else { return };
        match self.collect_export() {
            Ok(c) => match std::fs::write(&dest, export::zip(&c.files)) {
                Ok(()) => {
                    self.publish.log = c.warnings.clone();
                    self.publish.log.push(format!("Packed {} files ({}) into {}", c.files.len(), size_text(c.total_bytes()), dest.display()));
                    self.set_status(format!("Saved {}", dest.display()));
                }
                Err(e) => self.set_status(format!("Export failed: {e}")),
            },
            Err(e) => self.set_status(e),
        }
    }

    fn start_upload(&mut self) {
        let p = self.publish.profile.clone();
        if p.host.trim().is_empty() || p.user.trim().is_empty() {
            self.set_status("Fill in the server and user name");
            return;
        }
        let files = match self.collect_export() {
            Ok(c) => {
                self.publish.log = c.warnings;
                c.files
            }
            Err(e) => {
                self.set_status(e);
                return;
            }
        };
        // Remember the settings (and the password, if asked).
        let key = self.publish.site_key.clone();
        self.publish.settings.profiles.insert(key.clone(), p.clone());
        let mut pw: HashMap<String, String> = read_json(PASSWORDS);
        let had = pw.contains_key(&key);
        if p.remember_password {
            pw.insert(key.clone(), self.publish.password.clone());
        } else {
            pw.remove(&key);
        }
        if p.remember_password || had {
            if let Err(e) = write_private_json(PASSWORDS, &pw) {
                self.publish.log.push(format!("Could not save the password: {e}"));
            }
        }
        let state_key = format!("{key}|{}|{}", p.host.trim(), p.remote_dir.trim());
        let previous = self.publish.uploaded.get(&state_key).cloned().unwrap_or_default();
        let total = files.len();
        let todo: Vec<ExportFile> = files.into_iter().filter(|f| !p.only_changed || previous.get(&f.rel) != Some(&hash(&f.data))).collect();
        self.publish.log.push(format!("{} of {total} files to upload", todo.len()));
        let password = self.publish.password.clone();
        let job = Job { queue_id: None, site_key: key, state_key, profile: p };
        self.spawn_upload(job, password, todo, previous);
    }

    /// Runs an upload on a worker thread.
    fn spawn_upload(&mut self, job: Job, password: String, todo: Vec<ExportFile>, previous: HashMap<String, u64>) {
        let p = job.profile.clone();
        let tls = if p.secure && !p.sftp {
            match tls_config() {
                Ok(c) => Some(c),
                Err(e) => {
                    self.publish.log.push(format!("TLS setup failed: {e}"));
                    return;
                }
            }
        } else {
            None
        };
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let c2 = cancel.clone();
        self.publish.rx = Some(rx);
        self.publish.cancel = Some(cancel);
        self.publish.progress = (0, todo.len(), String::new());
        self.publish.job = Some(job);
        std::thread::spawn(move || {
            let r = upload(&p, &password, todo, previous, &c2, &tx, tls, RECONNECT_DELAYS);
            let _ = tx.send(Msg::Finished(r));
        });
    }

    fn queue_password(&self, e: &QueueEntry) -> String {
        if let Some(p) = self.publish.queue_passwords.get(&e.id).filter(|p| !p.is_empty()) {
            return p.clone();
        }
        if e.profile.remember_password {
            let pw: HashMap<String, String> = read_json(PASSWORDS);
            return pw.get(&e.site_key).cloned().unwrap_or_default();
        }
        String::new()
    }

    /// Uploads the files of a queue entry, as they were when the upload was interrupted.
    fn push_queue(&mut self, id: &str) {
        if self.publish.rx.is_some() {
            return;
        }
        let Some(e) = self.publish.queue.iter().find(|q| q.id == id).cloned() else { return };
        if self.publish.uploaded.is_empty() {
            self.publish.uploaded = read_json(UPLOADED);
        }
        let (files, missing) = self.publish.queued_files(&e);
        self.publish.log.clear();
        if !missing.is_empty() {
            self.publish.log.push(format!("{} queued file(s) are missing from the cache and are skipped", missing.len()));
        }
        self.publish.log.push(format!("Pushing {} saved file(s) to {}", files.len(), e.profile.host));
        let password = self.queue_password(&e);
        let previous = self.publish.uploaded.get(&e.state_key).cloned().unwrap_or_default();
        let job = Job { queue_id: Some(e.id.clone()), site_key: e.site_key.clone(), state_key: e.state_key.clone(), profile: e.profile.clone() };
        self.spawn_upload(job, password, files, previous);
    }

    fn poll_publish(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.publish.rx else { return };
        ctx.request_repaint_after(Duration::from_millis(100));
        let mut finished = None;
        let mut status = None;
        while let Ok(m) = rx.try_recv() {
            match m {
                Msg::Progress { done, total, file } => self.publish.progress = (done, total, file),
                Msg::Log(l) => self.publish.log.push(l),
                Msg::Status(s) => status = Some(s),
                Msg::Finished(r) => finished = Some(r),
            }
        }
        if let Some(s) = status {
            self.set_status(s);
        }
        let Some(outcome) = finished else { return };
        self.publish.rx = None;
        self.publish.cancel = None;
        let Some(job) = self.publish.job.take() else { return };
        // Whatever reached the server is recorded, also when the upload stopped half-way.
        let state = match &outcome {
            Outcome::Done { state, .. } | Outcome::Failed { state, .. } | Outcome::Interrupted { state, .. } | Outcome::UnknownHost { state, .. } => state.clone(),
        };
        self.publish.uploaded.insert(job.state_key.clone(), state);
        if let Err(e) = write_private_json(UPLOADED, &self.publish.uploaded) {
            self.publish.log.push(format!("Could not save the upload state: {e}"));
        }
        match outcome {
            Outcome::Done { uploaded, .. } => {
                self.publish.log.push(format!("Done: uploaded {uploaded} file{}", if uploaded == 1 { "" } else { "s" }));
                // A finished upload makes queued copies for the same server obsolete.
                let stale: Vec<String> = self.publish.queue.iter().filter(|q| q.state_key == job.state_key || Some(&q.id) == job.queue_id.as_ref()).map(|q| q.id.clone()).collect();
                if job.queue_id.is_none() && !stale.is_empty() {
                    self.publish.log.push("The older, unfinished upload for this server is no longer needed and was removed".into());
                }
                for id in stale {
                    self.publish.remove_queue_entry(&id);
                }
                if job.queue_id.is_some() {
                    self.publish.queue_notice = Some(format!("Pushed {uploaded} saved file(s) to {}.", job.profile.host));
                }
                self.set_status(if job.queue_id.is_some() { "Saved upload pushed to the server" } else { "Site published" });
            }
            Outcome::Failed { error, .. } => {
                self.publish.log.push(format!("Failed: {error}"));
                if let Some(id) = &job.queue_id {
                    if let Some(e) = self.publish.queue.iter_mut().find(|q| q.id == *id) {
                        e.error = error.clone();
                    }
                    self.publish.save_queue();
                }
                self.set_status(format!("Publishing failed: {error}"));
            }
            Outcome::Interrupted { error, remaining, .. } => {
                let n = remaining.len();
                self.publish.log.push(format!("The connection could not be restored: {error}"));
                match self.publish.enqueue(&job, &remaining, &error) {
                    Ok(dir) => {
                        let msg = format!(
                            "The connection to {} could not be restored. The {n} file{} that were not uploaded are saved on this computer ({}). Push them now, or later: WebCraft offers it again the next time it starts.",
                            job.profile.host,
                            if n == 1 { "" } else { "s" },
                            dir.display()
                        );
                        self.publish.log.push(format!("Saved {n} file(s) in the upload queue"));
                        self.publish.queue_notice = Some(msg);
                        self.publish.queue_open = true;
                        self.set_status(format!("Upload interrupted – {n} file(s) saved locally to push later"));
                    }
                    Err(e) => {
                        self.publish.log.push(format!("Could not save the files for later: {e}"));
                        self.set_status("Upload interrupted – publish again when the connection is back");
                    }
                }
            }
            Outcome::UnknownHost { fingerprint, .. } => {
                self.publish.log.push(format!("New server key: {fingerprint}"));
                self.publish.confirm_host = Some((job.profile.clone(), fingerprint, job.queue_id.clone()));
            }
        }
    }

    pub fn publish_window(&mut self, ctx: &egui::Context) {
        self.poll_publish(ctx);
        self.confirm_host_window(ctx);
        self.queue_window(ctx);
        if !self.publish.open {
            return;
        }
        let mut open = true;
        let mut action = None;
        let busy = self.publish.rx.is_some();
        let what = match (&self.project_root, self.pages.get(self.active).and_then(|p| p.page.path.clone())) {
            (Some(r), _) => format!("The whole site folder {}", r.display()),
            (None, Some(p)) => format!("{} and the files it uses", p.file_name().unwrap_or_default().to_string_lossy()),
            (None, None) => "Save the page first.".into(),
        };
        let waiting: usize = self.publish.queue.iter().filter(|q| q.site_key == self.publish.site_key).map(|q| q.files.len()).sum();
        egui::Window::new("Export & publish").default_width(460.0).resizable(true).open(&mut open).show(ctx, |ui| {
            ui.label(RichText::new(what).small());
            ui.checkbox(&mut self.publish.settings.clean, "Remove WebCraft's component and master page markers (data-wc-…)");
            ui.horizontal(|ui| {
                if ui.add_enabled(!busy, egui::Button::new("Export to folder…")).clicked() {
                    action = Some(0);
                }
                if ui.add_enabled(!busy, egui::Button::new("Export as ZIP…")).clicked() {
                    action = Some(1);
                }
            });
            ui.separator();
            if waiting > 0 {
                egui::Frame::NONE.fill(Color32::from_rgb(230, 150, 60).gamma_multiply(0.2)).corner_radius(4.0).inner_margin(6.0).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("⚠ {waiting} file(s) from an interrupted upload are waiting on this computer."));
                        if ui.small_button("Show…").clicked() {
                            action = Some(4);
                        }
                    });
                });
            }
            ui.label(RichText::new("Publish to a web host").strong());
            let p = &mut self.publish.profile;
            ui.horizontal(|ui| {
                ui.label("Connection");
                let before = p.protocol();
                if ui.selectable_label(p.protocol() == "FTPS", "FTPS").on_hover_text("FTP secured with TLS").clicked() {
                    p.sftp = false;
                    p.secure = true;
                }
                if ui.selectable_label(p.sftp, "SFTP").on_hover_text("File transfer over SSH").clicked() {
                    p.sftp = true;
                }
                if ui.selectable_label(p.protocol() == "FTP", "FTP").on_hover_text("Unencrypted").clicked() {
                    p.sftp = false;
                    p.secure = false;
                }
                // Follow the protocol's usual port.
                if before != p.protocol() {
                    if p.sftp && p.port == 21 {
                        p.port = 22;
                    } else if !p.sftp && p.port == 22 {
                        p.port = 21;
                    }
                }
            });
            egui::Grid::new("ftp").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                ui.label("Server");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut p.host).hint_text(if p.sftp { "ssh.example.com" } else { "ftp.example.com" }).desired_width(220.0));
                    ui.label("Port");
                    ui.add(egui::DragValue::new(&mut p.port).range(1..=65535));
                });
                ui.end_row();
                ui.label("User");
                ui.add(egui::TextEdit::singleline(&mut p.user).desired_width(220.0));
                ui.end_row();
                if p.sftp {
                    ui.label("Key file");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut p.key_file).hint_text("optional, e.g. ~/.ssh/id_ed25519").desired_width(180.0));
                        if ui.small_button("Browse…").clicked() {
                            let start = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(|h| PathBuf::from(h).join(".ssh"));
                            let mut d = rfd::FileDialog::new().set_title("Choose your private SSH key");
                            if let Some(s) = start.filter(|s| s.is_dir()) {
                                d = d.set_directory(s);
                            }
                            if let Some(f) = d.pick_file() {
                                p.key_file = f.display().to_string();
                            }
                        }
                    });
                    ui.end_row();
                }
                ui.label(if p.sftp && !p.key_file.trim().is_empty() { "Passphrase" } else { "Password" });
                ui.add(egui::TextEdit::singleline(&mut self.publish.password).password(true).desired_width(220.0));
                ui.end_row();
                ui.label("Folder");
                ui.add(egui::TextEdit::singleline(&mut p.remote_dir).hint_text("/public_html").desired_width(220.0));
                ui.end_row();
            });
            if p.protocol() == "FTP" {
                ui.label(RichText::new("Plain FTP sends your password and files unencrypted. Only use it when your host offers nothing else.").small().color(Color32::from_rgb(230, 150, 60)));
            }
            ui.checkbox(&mut p.only_changed, "Only upload files that changed since the last publish");
            ui.checkbox(&mut p.remember_password, "Remember the password on this computer");
            ui.label(RichText::new("If the connection drops, WebCraft reconnects and carries on. If the server stays unreachable, the rest is saved on this computer to push later.").small().weak());
            ui.horizontal(|ui| {
                if !busy {
                    if ui.button("Publish").clicked() {
                        action = Some(2);
                    }
                } else {
                    if ui.button("Cancel").clicked() {
                        action = Some(3);
                    }
                    let (d, t, f) = &self.publish.progress;
                    ui.add(egui::ProgressBar::new(if *t == 0 { 0.0 } else { *d as f32 / *t as f32 }).desired_width(200.0).text(format!("{d}/{t}")));
                    ui.label(RichText::new(f).small().weak());
                }
            });
            if !self.publish.log.is_empty() {
                ui.separator();
                egui::ScrollArea::vertical().max_height(140.0).stick_to_bottom(true).show(ui, |ui| {
                    for l in &self.publish.log {
                        ui.label(RichText::new(l).small().monospace());
                    }
                });
            }
        });
        if !open {
            self.publish.open = false;
            self.publish.settings.profiles.insert(self.publish.site_key.clone(), self.publish.profile.clone());
        }
        match action {
            Some(0) => self.export_to_folder(),
            Some(1) => self.export_zip(),
            Some(2) => self.start_upload(),
            Some(3) => {
                if let Some(c) = &self.publish.cancel {
                    c.store(true, Ordering::Relaxed);
                }
            }
            Some(4) => self.publish.queue_open = true,
            _ => {}
        }
    }

    /// Asks the user to trust an SFTP server seen for the first time.
    fn confirm_host_window(&mut self, ctx: &egui::Context) {
        let Some((profile, fp, queue_id)) = self.publish.confirm_host.clone() else { return };
        let mut answer = None;
        egui::Window::new("Trust this server?").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label(format!("This is the first connection to {} (port {}). Its key fingerprint is:", profile.host.trim(), profile.port));
            ui.add_space(4.0);
            ui.label(RichText::new(&fp).monospace().strong());
            ui.add_space(4.0);
            ui.label(RichText::new("Compare it with the fingerprint your host shows (control panel or support page). WebCraft remembers it and refuses the server if it ever changes.").small());
            ui.horizontal(|ui| {
                if ui.button("Trust and continue").clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            Some(true) => {
                self.publish.confirm_host = None;
                if let Err(e) = crate::sftp::trust_host(&profile.host, profile.port, &fp) {
                    self.publish.log.push(format!("Could not save the server key: {e}"));
                    return;
                }
                match queue_id {
                    Some(id) => self.push_queue(&id),
                    None => self.start_upload(),
                }
            }
            Some(false) => {
                self.publish.confirm_host = None;
                self.publish.log.push("Not connected: the server key was not trusted".into());
            }
            None => {}
        }
    }

    /// Interrupted uploads waiting on this computer.
    fn queue_window(&mut self, ctx: &egui::Context) {
        if !self.publish.queue_open {
            return;
        }
        if self.publish.queue.is_empty() && self.publish.queue_notice.is_none() {
            self.publish.queue_open = false;
            return;
        }
        let busy = self.publish.rx.is_some();
        let running = self.publish.job.as_ref().and_then(|j| j.queue_id.clone());
        let mut open = true;
        let mut push = None;
        let mut discard = None;
        let mut later = false;
        let entries = self.publish.queue.clone();
        egui::Window::new("Unfinished uploads").default_width(480.0).open(&mut open).show(ctx, |ui| {
            if let Some(n) = &self.publish.queue_notice {
                egui::Frame::NONE.fill(Color32::from_rgb(230, 150, 60).gamma_multiply(0.2)).corner_radius(4.0).inner_margin(6.0).show(ui, |ui| {
                    ui.label(n);
                });
                ui.add_space(4.0);
            }
            if entries.is_empty() {
                ui.label("Nothing is waiting.");
            } else {
                ui.label(RichText::new("These uploads were interrupted because the connection to the server was lost. The files are kept on this computer until you push or discard them.").small());
            }
            for e in &entries {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let site = Path::new(&e.site_key).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| e.site_key.clone());
                    ui.label(RichText::new(format!("{site} → {} ({})", e.profile.host, e.profile.protocol())).strong());
                    ui.label(RichText::new(format!("{} file(s) · saved {} · folder {}", e.files.len(), ago(e.saved), if e.profile.remote_dir.is_empty() { "/" } else { &e.profile.remote_dir })).small());
                    if !e.error.is_empty() {
                        ui.label(RichText::new(format!("Last error: {}", e.error)).small().weak());
                    }
                    let needs_pw = !e.profile.remember_password && !(e.profile.sftp && !e.profile.key_file.trim().is_empty());
                    ui.horizontal(|ui| {
                        if needs_pw {
                            let pw = self.publish.queue_passwords.entry(e.id.clone()).or_default();
                            ui.add(egui::TextEdit::singleline(pw).password(true).hint_text("password").desired_width(140.0));
                        }
                        if running.as_deref() == Some(e.id.as_str()) {
                            let (d, t, _) = &self.publish.progress;
                            ui.add(egui::ProgressBar::new(if *t == 0 { 0.0 } else { *d as f32 / *t as f32 }).desired_width(160.0).text(format!("{d}/{t}")));
                        } else {
                            if ui.add_enabled(!busy, egui::Button::new("Push now")).clicked() {
                                push = Some(e.id.clone());
                            }
                            if ui.add_enabled(!busy, egui::Button::new("Discard")).on_hover_text("Delete the saved files; publish again later to upload the current site").clicked() {
                                discard = Some(e.id.clone());
                            }
                        }
                    });
                });
            }
            if busy && running.is_some() {
                if let Some(l) = self.publish.log.last() {
                    ui.label(RichText::new(l).small().monospace());
                }
            }
            ui.horizontal(|ui| {
                if ui.button(if entries.is_empty() { "Close" } else { "Later" }).on_hover_text("WebCraft asks again the next time it starts").clicked() {
                    later = true;
                }
            });
        });
        if let Some(id) = push {
            self.publish.queue_notice = None;
            self.push_queue(&id);
        }
        if let Some(id) = discard {
            self.publish.remove_queue_entry(&id);
            self.publish.queue_notice = None;
            self.set_status("Discarded the saved upload");
        }
        if !open || later {
            self.publish.queue_open = false;
            self.publish.queue_notice = None;
        }
    }
}

fn size_text(b: u64) -> String {
    if b >= 1 << 20 {
        format!("{:.1} MB", b as f64 / (1u64 << 20) as f64)
    } else {
        format!("{} KB", b.div_ceil(1024))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Ctl {
        files: HashMap<String, Vec<u8>>,
        stors: usize,
        /// Drop the control connection when this STOR starts.
        drop_at: Option<usize>,
        /// After the drop, close every new connection right away (server unreachable).
        dead_after_drop: bool,
        dead: bool,
        connections: usize,
        dirs: Vec<String>,
    }

    /// A tiny FTP server that stores uploads in memory and can lose the connection on purpose.
    fn mock_server(ctl: Arc<Mutex<Ctl>>) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for sock in listener.incoming() {
                let Ok(sock) = sock else { continue };
                {
                    let mut c = ctl.lock().unwrap();
                    c.connections += 1;
                    if c.dead {
                        continue; // dropped: the client sees a closed connection
                    }
                }
                let ctl = ctl.clone();
                std::thread::spawn(move || session(sock, ctl));
            }
        });
        port
    }

    fn session(sock: TcpStream, ctl: Arc<Mutex<Ctl>>) {
        let mut w = sock.try_clone().unwrap();
        let mut r = BufReader::new(sock);
        let _ = w.write_all(b"220-Welcome\r\n220 Ready\r\n");
        let mut data_listener: Option<TcpListener> = None;
        let mut rnfr: Option<String> = None;
        loop {
            let mut line = String::new();
            if r.read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
            let line = line.trim_end().to_string();
            let (cmd, arg) = line.split_once(' ').unwrap_or((line.as_str(), ""));
            let reply: String = match cmd {
                "USER" => "331 Password please".into(),
                "PASS" if arg == "secret" => "230 Logged in".into(),
                "PASS" => "530 Login incorrect".into(),
                "TYPE" => "200 OK".into(),
                "MKD" => {
                    ctl.lock().unwrap().dirs.push(arg.to_string());
                    format!("257 \"{arg}\" created")
                }
                "PASV" => {
                    let l = TcpListener::bind("127.0.0.1:0").unwrap();
                    let p = l.local_addr().unwrap().port();
                    data_listener = Some(l);
                    format!("227 Entering Passive Mode (10,0,0,1,{},{})", p / 256, p % 256)
                }
                "STOR" => {
                    let drop_now = {
                        let mut c = ctl.lock().unwrap();
                        c.stors += 1;
                        if c.drop_at == Some(c.stors) {
                            c.drop_at = None;
                            c.dead = c.dead_after_drop;
                            true
                        } else {
                            false
                        }
                    };
                    if drop_now {
                        let _ = w.shutdown(std::net::Shutdown::Both);
                        return;
                    }
                    let _ = w.write_all(b"150 Go\r\n");
                    let (mut d, _) = data_listener.take().unwrap().accept().unwrap();
                    let mut buf = Vec::new();
                    d.read_to_end(&mut buf).unwrap();
                    ctl.lock().unwrap().files.insert(arg.to_string(), buf);
                    "226 Done".into()
                }
                "RNFR" => {
                    rnfr = Some(arg.to_string());
                    "350 Ready".into()
                }
                "RNTO" => {
                    let mut c = ctl.lock().unwrap();
                    match rnfr.take().and_then(|f| c.files.remove(&f)) {
                        Some(data) => {
                            c.files.insert(arg.to_string(), data);
                            "250 Renamed".into()
                        }
                        None => "550 No such file".into(),
                    }
                }
                "DELE" => {
                    ctl.lock().unwrap().files.remove(arg);
                    "250 Deleted".into()
                }
                "QUIT" => {
                    let _ = w.write_all(b"221 Bye\r\n");
                    break;
                }
                _ => "502 Not implemented".into(),
            };
            if w.write_all(format!("{reply}\r\n").as_bytes()).is_err() {
                break;
            }
        }
    }

    fn profile(port: u16) -> FtpProfile {
        FtpProfile { host: "127.0.0.1".into(), port, user: "me".into(), remote_dir: "/www/".into(), secure: false, ..Default::default() }
    }

    fn files() -> Vec<ExportFile> {
        vec![
            ExportFile { rel: "index.html".into(), data: b"<p>hi</p>".to_vec() },
            ExportFile { rel: "css/site.css".into(), data: b"body{}".to_vec() },
            ExportFile { rel: "img/logo.png".into(), data: vec![1, 2, 3] },
        ]
    }

    fn run(port: u16, password: &str, delays: &[u64]) -> Outcome {
        let previous = HashMap::from([("old.css".to_string(), hash(b"same"))]);
        let (tx, _rx) = channel();
        upload(&profile(port), password, files(), previous, &AtomicBool::new(false), &tx, None, delays)
    }

    #[test]
    fn uploads_over_ftp() {
        let ctl = Arc::new(Mutex::new(Ctl::default()));
        let port = mock_server(ctl.clone());
        let Outcome::Done { uploaded, state } = run(port, "secret", &[0]) else { panic!("upload failed") };
        assert_eq!(uploaded, 3);
        assert_eq!(state.len(), 4);
        let c = ctl.lock().unwrap();
        assert_eq!(c.files.get("/www/index.html").map(Vec::as_slice), Some(&b"<p>hi</p>"[..]));
        assert_eq!(c.files.get("/www/css/site.css").map(Vec::as_slice), Some(&b"body{}"[..]));
        assert!(!c.files.keys().any(|k| k.ends_with(".wc-upload")), "temporary files are renamed into place: {:?}", c.files.keys());
        assert_eq!(c.dirs, ["/www", "/www/css", "/www/img"]);
    }

    #[test]
    fn reconnects_after_a_dropped_connection() {
        let ctl = Arc::new(Mutex::new(Ctl { drop_at: Some(2), ..Default::default() }));
        let port = mock_server(ctl.clone());
        let Outcome::Done { uploaded, state } = run(port, "secret", &[0, 0]) else { panic!("did not recover") };
        assert_eq!(uploaded, 3);
        assert_eq!(state.len(), 4);
        let c = ctl.lock().unwrap();
        assert_eq!(c.connections, 2, "one reconnect");
        assert_eq!(c.files.len(), 3);
    }

    #[test]
    fn keeps_the_rest_when_the_server_stays_away() {
        let ctl = Arc::new(Mutex::new(Ctl { drop_at: Some(2), dead_after_drop: true, ..Default::default() }));
        let port = mock_server(ctl.clone());
        let Outcome::Interrupted { remaining, state, error } = run(port, "secret", &[0, 0]) else { panic!("expected an interruption") };
        let rels: Vec<&str> = remaining.iter().map(|f| f.rel.as_str()).collect();
        assert_eq!(rels, ["css/site.css", "img/logo.png"]);
        assert!(state.contains_key("index.html") && !state.contains_key("css/site.css"));
        assert!(!error.is_empty());
        assert_eq!(ctl.lock().unwrap().connections, 3, "two reconnect attempts");
    }

    #[test]
    fn wrong_password_is_not_retried() {
        let ctl = Arc::new(Mutex::new(Ctl::default()));
        let port = mock_server(ctl.clone());
        let Outcome::Failed { error, .. } = run(port, "nope", &[0, 0]) else { panic!("expected a failure") };
        assert!(error.contains("Login failed") && error.contains("530"), "{error}");
        assert_eq!(ctl.lock().unwrap().connections, 1);
    }

    #[test]
    fn ftp_errors_are_classified() {
        assert!(matches!(classify_ftp("STOR → 421 Service not available".into()), RemoteError::Retry(_)));
        assert!(matches!(classify_ftp("STOR → 553 Not allowed".into()), RemoteError::Fatal(_)));
        assert!(matches!(classify_ftp("Connection error: reset".into()), RemoteError::Retry(_)));
        assert!(matches!(classify_ftp("Login failed: 530 no".into()), RemoteError::Fatal(_)));
    }

    #[test]
    fn target_folder_is_created_too() {
        assert_eq!(root_dirs("/"), Vec::<String>::new());
        assert_eq!(root_dirs(""), Vec::<String>::new());
        assert_eq!(root_dirs("www/site/"), ["www", "www/site"]);
        assert_eq!(root_dirs("/home/me/public_html"), ["/home", "/home/me", "/home/me/public_html"]);
    }

    #[test]
    fn queue_paths_stay_inside_the_cache() {
        let d = Path::new("/cache/q1");
        assert_eq!(cache_path(d, "css/site.css"), Some(d.join("css/site.css")));
        assert_eq!(cache_path(d, "../evil"), None);
        assert_eq!(cache_path(d, "/etc/passwd"), None);
    }

    /// Against a real SSH server: `WC_SFTP_TEST=host:port:user:password:keyfile:encrypted_keyfile:passphrase:remote_dir`.
    #[test]
    #[ignore]
    fn sftp_against_a_real_server() {
        let Ok(spec) = std::env::var("WC_SFTP_TEST") else { return };
        let v: Vec<&str> = spec.split(':').collect();
        let (host, port, user, pw, key, enc, pass, dir) = (v[0], v[1].parse::<u16>().unwrap(), v[2], v[3], v[4], v[5], v[6], v[7]);
        let connect = |pw: &str, key: &str| crate::sftp::Sftp::connect(host, port, user, pw, key);
        // Unknown server: the fingerprint is reported, nothing is sent.
        let fp = match connect(pw, "") {
            Err(RemoteError::UnknownHost(fp)) => fp,
            other => panic!("expected an unknown host, got {:?}", other.err()),
        };
        assert!(fp.starts_with("SHA256:"), "{fp}");
        // A changed key is refused.
        crate::sftp::trust_host(host, port, "SHA256:something-else").unwrap();
        match connect(pw, "") {
            Err(RemoteError::Fatal(e)) => assert!(e.contains("changed"), "{e}"),
            other => panic!("expected a refusal, got {:?}", other.err()),
        }
        crate::sftp::trust_host(host, port, &fp).unwrap();
        // Password, key, encrypted key.
        match connect("wrong", "") {
            Err(RemoteError::Fatal(e)) => assert!(e.contains("Login failed"), "{e}"),
            other => panic!("expected a login failure, got {:?}", other.err()),
        }
        connect("", key).map(|c| Box::new(c) as Box<dyn RemoteFs>).unwrap().quit();
        connect(pass, enc).map(|c| Box::new(c) as Box<dyn RemoteFs>).unwrap().quit();
        // Upload twice (the second time replaces the files).
        let p = FtpProfile { host: host.into(), port, user: user.into(), remote_dir: dir.into(), sftp: true, ..Default::default() };
        for round in 0..2 {
            let mut f = files();
            f[0].data = format!("<p>round {round}</p>").into_bytes();
            let (tx, _rx) = channel();
            let r = upload(&p, pw, f, HashMap::new(), &AtomicBool::new(false), &tx, None, &[0]);
            match r {
                Outcome::Done { uploaded, .. } => assert_eq!(uploaded, 3),
                Outcome::Failed { error, .. } | Outcome::Interrupted { error, .. } => panic!("{error}"),
                Outcome::UnknownHost { .. } => panic!("host should be trusted"),
            }
        }
    }
}
