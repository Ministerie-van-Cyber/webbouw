//! Exporting the site (to a folder or a ZIP file) and publishing it to a web host over FTP,
//! preferably secured with TLS (explicit FTPS).

use std::collections::HashMap;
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
    pub only_changed: bool,
    pub remember_password: bool,
}

impl Default for FtpProfile {
    fn default() -> Self {
        Self { host: String::new(), port: 21, user: String::new(), remote_dir: "/".into(), secure: true, only_changed: true, remember_password: false }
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
    Finished(Result<(usize, HashMap<String, u64>), String>),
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
    state_key: String,
}

// ---------------------------------------------------------------------------------------------
// Files in the app's settings folder (owner-only)

fn data_file(name: &str) -> Option<PathBuf> {
    eframe::storage_dir("webcraft").map(|d| d.join(name))
}

fn read_json<T: for<'de> Deserialize<'de> + Default>(name: &str) -> T {
    data_file(name).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Writes a JSON file only the user can read.
fn write_private_json<T: Serialize>(name: &str, value: &T) -> io::Result<()> {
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
        r.map_err(|e| format!("Upload of {path} failed: {e}"))?;
        closed.map_err(|e| format!("Upload of {path} failed: {e}"))?;
        self.expect(&[226, 250]).map(|_| ()).map_err(|e| format!("Upload of {path} failed: {e}"))
    }

    pub fn quit(mut self) {
        let _ = self.cmd("QUIT", &[221]);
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

/// Uploads files; returns the number uploaded and the hashes of everything now on the server.
fn upload(
    p: &FtpProfile,
    password: &str,
    files: Vec<ExportFile>,
    previous: HashMap<String, u64>,
    cancel: &AtomicBool,
    tx: &Sender<Msg>,
    tls: Option<Arc<rustls::ClientConfig>>,
) -> Result<(usize, HashMap<String, u64>), String> {
    let _ = tx.send(Msg::Log(format!("Connecting to {}…", p.host)));
    let mut ftp = Ftp::connect(p.host.trim(), p.port, p.user.trim(), password, tls)?;
    let _ = tx.send(Msg::Log(if p.secure { "Logged in (encrypted)".into() } else { "Logged in".into() }));
    let mut state = previous.clone();
    let todo: Vec<&ExportFile> = files.iter().filter(|f| !p.only_changed || previous.get(&f.rel) != Some(&hash(&f.data))).collect();
    if todo.is_empty() {
        let _ = tx.send(Msg::Log("Everything is up to date".into()));
    }
    let mut made: Vec<String> = Vec::new();
    for (i, f) in todo.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            ftp.quit();
            return Err("Cancelled".into());
        }
        let _ = tx.send(Msg::Progress { done: i, total: todo.len(), file: f.rel.clone() });
        // Folders first, outermost first.
        let parts: Vec<&str> = f.rel.split('/').collect();
        for n in 1..parts.len() {
            let dir = parts[..n].join("/");
            if !made.contains(&dir) {
                ftp.mkdir(&remote_path(&p.remote_dir, &dir))?;
                made.push(dir);
            }
        }
        ftp.put(&remote_path(&p.remote_dir, &f.rel), &f.data)?;
        state.insert(f.rel.clone(), hash(&f.data));
    }
    let _ = tx.send(Msg::Progress { done: todo.len(), total: todo.len(), file: String::new() });
    ftp.quit();
    Ok((todo.len(), state))
}

// ---------------------------------------------------------------------------------------------
// UI

impl PublishState {
    pub fn new(settings: PublishSettings) -> Self {
        Self { settings, ..Default::default() }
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
        let tls = if p.secure {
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
        let password = self.publish.password.clone();
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let c2 = cancel.clone();
        self.publish.rx = Some(rx);
        self.publish.cancel = Some(cancel);
        self.publish.progress = (0, files.len(), String::new());
        self.publish.log.push(format!("Checking {} files…", files.len()));
        std::thread::spawn(move || {
            let r = upload(&p, &password, files, previous, &c2, &tx, tls);
            let _ = tx.send(Msg::Finished(r));
        });
        self.publish.site_key = key;
        self.publish.state_key = state_key;
    }

    fn poll_publish(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.publish.rx else { return };
        ctx.request_repaint_after(Duration::from_millis(100));
        let mut finished = None;
        while let Ok(m) = rx.try_recv() {
            match m {
                Msg::Progress { done, total, file } => self.publish.progress = (done, total, file),
                Msg::Log(l) => self.publish.log.push(l),
                Msg::Finished(r) => finished = Some(r),
            }
        }
        if let Some(r) = finished {
            self.publish.rx = None;
            self.publish.cancel = None;
            match r {
                Ok((n, state)) => {
                    self.publish.uploaded.insert(self.publish.state_key.clone(), state);
                    if let Err(e) = write_private_json(UPLOADED, &self.publish.uploaded) {
                        self.publish.log.push(format!("Could not save the upload state: {e}"));
                    }
                    self.publish.log.push(format!("Done: uploaded {n} file{}", if n == 1 { "" } else { "s" }));
                    self.set_status("Site published");
                }
                Err(e) => {
                    self.publish.log.push(format!("Failed: {e}"));
                    self.set_status("Publishing failed – see Export & publish");
                }
            }
        }
    }

    pub fn publish_window(&mut self, ctx: &egui::Context) {
        self.poll_publish(ctx);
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
            ui.label(RichText::new("Publish to a web host (FTP)").strong());
            let p = &mut self.publish.profile;
            egui::Grid::new("ftp").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                ui.label("Server");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut p.host).hint_text("ftp.example.com").desired_width(220.0));
                    ui.label("Port");
                    ui.add(egui::DragValue::new(&mut p.port).range(1..=65535));
                });
                ui.end_row();
                ui.label("User");
                ui.add(egui::TextEdit::singleline(&mut p.user).desired_width(220.0));
                ui.end_row();
                ui.label("Password");
                ui.add(egui::TextEdit::singleline(&mut self.publish.password).password(true).desired_width(220.0));
                ui.end_row();
                ui.label("Folder");
                ui.add(egui::TextEdit::singleline(&mut p.remote_dir).hint_text("/public_html").desired_width(220.0));
                ui.end_row();
            });
            ui.checkbox(&mut p.secure, "Secure connection (FTPS)");
            if !p.secure {
                ui.label(RichText::new("Plain FTP sends your password and files unencrypted. Only use it when your host offers nothing else.").small().color(Color32::from_rgb(230, 150, 60)));
            }
            ui.checkbox(&mut p.only_changed, "Only upload files that changed since the last publish");
            ui.checkbox(&mut p.remember_password, "Remember the password on this computer");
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
            _ => {}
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

    /// A tiny FTP server that stores uploads in memory.
    fn mock_server(store: Arc<Mutex<Vec<(String, Vec<u8>)>>>) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (sock, _) = listener.accept().unwrap();
            let mut w = sock.try_clone().unwrap();
            let mut r = BufReader::new(sock);
            w.write_all(b"220-Welcome\r\n220 Ready\r\n").unwrap();
            let mut data_listener: Option<TcpListener> = None;
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap() == 0 {
                    break;
                }
                let line = line.trim_end().to_string();
                let (cmd, arg) = line.split_once(' ').unwrap_or((line.as_str(), ""));
                let reply: String = match cmd {
                    "USER" => "331 Password please".into(),
                    "PASS" if arg == "secret" => "230 Logged in".into(),
                    "PASS" => "530 Login incorrect".into(),
                    "TYPE" => "200 OK".into(),
                    "MKD" if arg.ends_with("/css") && store.lock().unwrap().iter().any(|(p, _)| p == "dir:css") => "550 Exists".into(),
                    "MKD" => {
                        store.lock().unwrap().push(("dir:css".into(), Vec::new()));
                        format!("257 \"{arg}\" created")
                    }
                    "PASV" => {
                        let l = TcpListener::bind("127.0.0.1:0").unwrap();
                        let p = l.local_addr().unwrap().port();
                        data_listener = Some(l);
                        format!("227 Entering Passive Mode (10,0,0,1,{},{})", p / 256, p % 256)
                    }
                    "STOR" => {
                        w.write_all(b"150 Go\r\n").unwrap();
                        let (mut d, _) = data_listener.take().unwrap().accept().unwrap();
                        let mut buf = Vec::new();
                        d.read_to_end(&mut buf).unwrap();
                        store.lock().unwrap().push((arg.to_string(), buf));
                        "226 Done".into()
                    }
                    "QUIT" => {
                        w.write_all(b"221 Bye\r\n").unwrap();
                        break;
                    }
                    _ => "502 Not implemented".into(),
                };
                w.write_all(format!("{reply}\r\n").as_bytes()).unwrap();
            }
        });
        port
    }

    #[test]
    fn uploads_over_ftp() {
        let store = Arc::new(Mutex::new(Vec::new()));
        let port = mock_server(store.clone());
        let profile = FtpProfile { host: "127.0.0.1".into(), port, user: "me".into(), remote_dir: "/www/".into(), secure: false, only_changed: true, remember_password: false };
        let files = vec![
            ExportFile { rel: "index.html".into(), data: b"<p>hi</p>".to_vec() },
            ExportFile { rel: "css/site.css".into(), data: b"body{}".to_vec() },
            ExportFile { rel: "css/old.css".into(), data: b"same".to_vec() },
        ];
        let previous = HashMap::from([("css/old.css".to_string(), hash(b"same"))]);
        let (tx, _rx) = channel();
        let (n, state) = upload(&profile, "secret", files, previous, &AtomicBool::new(false), &tx, None).unwrap();
        assert_eq!(n, 2);
        assert_eq!(state.len(), 3);
        let got = store.lock().unwrap().clone();
        assert!(got.contains(&("/www/index.html".to_string(), b"<p>hi</p>".to_vec())), "{got:?}");
        assert!(got.contains(&("/www/css/site.css".to_string(), b"body{}".to_vec())));
        assert!(!got.iter().any(|(p, _)| p.ends_with("old.css")));
    }

    #[test]
    fn wrong_password_is_reported() {
        let port = mock_server(Arc::new(Mutex::new(Vec::new())));
        let err = Ftp::connect("127.0.0.1", port, "me", "nope", None).err().unwrap();
        assert!(err.contains("Login failed") && err.contains("530"), "{err}");
    }
}
