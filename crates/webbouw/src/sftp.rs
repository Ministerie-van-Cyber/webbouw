//! SFTP (file transfer over SSH) for publishing, with host-key checking like `ssh` does:
//! the first connection shows the server's fingerprint for the user to confirm, later
//! connections refuse a server whose key changed.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::client::{self, Handle};
use russh::keys::{HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh_sftp::client::SftpSession;

use crate::publish::{RemoteError, RemoteFs};

const KNOWN_HOSTS: &str = "publish-known-hosts.json";

/// Fingerprints of SFTP servers the user trusted ("host:port" → "SHA256:…").
pub fn trusted_hosts() -> HashMap<String, String> {
    crate::publish::read_json(KNOWN_HOSTS)
}

pub fn trust_host(host: &str, port: u16, fingerprint: &str) -> std::io::Result<()> {
    let mut all = trusted_hosts();
    all.insert(host_key(host, port), fingerprint.to_string());
    crate::publish::write_private_json(KNOWN_HOSTS, &all)
}

fn host_key(host: &str, port: u16) -> String {
    format!("{}:{port}", host.trim().to_ascii_lowercase())
}

/// What the host-key check found, for the error message.
#[derive(Clone, Debug, Default)]
enum KeyCheck {
    #[default]
    NotChecked,
    Trusted,
    Unknown(String),
    Changed { expected: String, got: String },
}

struct Client {
    host: String,
    port: u16,
    trusted: Option<String>,
    result: Arc<Mutex<KeyCheck>>,
}

impl client::Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        let public = match key {
            PublicKeyOrCertificate::PublicKey { key, .. } => key.clone(),
            PublicKeyOrCertificate::Certificate(c) => c.public_key().clone().into(),
        };
        let fp = public.fingerprint(HashAlg::Sha256).to_string();
        let check = match &self.trusted {
            Some(t) if *t == fp => KeyCheck::Trusted,
            Some(t) => KeyCheck::Changed { expected: t.clone(), got: fp },
            // Also accept a key the user's own ssh already knows (~/.ssh/known_hosts).
            None => match russh::keys::check_known_hosts(&self.host, self.port, &public) {
                Ok(true) => {
                    let _ = trust_host(&self.host, self.port, &fp);
                    KeyCheck::Trusted
                }
                Err(russh::keys::Error::KeyChanged { .. }) => KeyCheck::Changed { expected: "the key in ~/.ssh/known_hosts".into(), got: fp },
                _ => KeyCheck::Unknown(fp),
            },
        };
        let ok = matches!(check, KeyCheck::Trusted);
        *self.result.lock().unwrap() = check;
        Ok(ok)
    }
}

pub struct Sftp {
    rt: tokio::runtime::Runtime,
    handle: Handle<Client>,
    sftp: SftpSession,
}

fn io_err(e: impl std::fmt::Display) -> RemoteError {
    RemoteError::retry(format!("Connection error: {e}"))
}

fn sftp_err(what: &str, e: russh_sftp::client::error::Error) -> RemoteError {
    use russh_sftp::client::error::Error as E;
    use russh_sftp::protocol::StatusCode as S;
    match &e {
        E::Status(s) if !matches!(s.status_code, S::NoConnection | S::ConnectionLost) => RemoteError::fatal(format!("{what}: {e}")),
        _ => RemoteError::retry(format!("{what}: {e}")),
    }
}

impl Sftp {
    /// Connects and logs in with a key file (if given; `password` unlocks an encrypted key) and/or
    /// a password.
    pub fn connect(host: &str, port: u16, user: &str, password: &str, key_file: &str) -> Result<Sftp, RemoteError> {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| RemoteError::fatal(e.to_string()))?;
        let host = host.trim().to_string();
        let result = Arc::new(Mutex::new(KeyCheck::NotChecked));
        let trusted = trusted_hosts().get(&host_key(&host, port)).cloned();
        let client = Client { host: host.clone(), port, trusted, result: result.clone() };
        let config = Arc::new(client::Config {
            inactivity_timeout: Some(Duration::from_secs(60)),
            keepalive_interval: Some(Duration::from_secs(15)),
            keepalive_max: 3,
            ..Default::default()
        });
        let (handle, sftp) = rt.block_on(async {
            let connecting = client::connect(config, (host.as_str(), port), client);
            let mut handle = match tokio::time::timeout(Duration::from_secs(30), connecting).await {
                Err(_) => return Err(RemoteError::retry(format!("Can't connect to {host}:{port}: timed out"))),
                Ok(Ok(h)) => h,
                Ok(Err(e)) => {
                    return Err(match result.lock().unwrap().clone() {
                        KeyCheck::Unknown(fp) => RemoteError::UnknownHost(fp),
                        KeyCheck::Changed { expected, got } => RemoteError::fatal(format!(
                            "WARNING: the server's key changed (expected {expected}, got {got}). This can mean someone is intercepting the connection. If your host really changed its key, remove the old one under “Trusted servers”."
                        )),
                        _ => RemoteError::retry(format!("Can't connect to {host}:{port}: {e}")),
                    });
                }
            };
            let mut ok = false;
            let mut why = String::new();
            if !key_file.trim().is_empty() {
                let pass = (!password.is_empty()).then_some(password);
                match russh::keys::load_secret_key(Path::new(key_file.trim()), pass) {
                    Ok(key) => {
                        let hash = handle.best_supported_rsa_hash().await.ok().flatten().flatten();
                        match handle.authenticate_publickey(user, PrivateKeyWithHashAlg::new(Arc::new(key), hash)).await {
                            Ok(r) if r.success() => ok = true,
                            Ok(_) => why = "the server did not accept the key".into(),
                            Err(e) => return Err(io_err(e)),
                        }
                    }
                    Err(e) => why = format!("could not read the key file: {e}"),
                }
            }
            if !ok && !password.is_empty() {
                match handle.authenticate_password(user, password).await {
                    Ok(r) if r.success() => ok = true,
                    Ok(_) => why = "wrong user name or password".into(),
                    Err(e) => return Err(io_err(e)),
                }
            }
            if !ok {
                if why.is_empty() {
                    why = "enter a password or choose a key file".into();
                }
                return Err(RemoteError::fatal(format!("Login failed: {why}")));
            }
            let channel = handle.channel_open_session().await.map_err(io_err)?;
            channel.request_subsystem(true, "sftp").await.map_err(io_err)?;
            let cfg = russh_sftp::client::Config::default();
            let sftp = SftpSession::new_with_config(channel.into_stream(), cfg).await.map_err(|e| sftp_err("SFTP start failed", e))?;
            Ok((handle, sftp))
        })?;
        Ok(Sftp { rt, handle, sftp })
    }
}

impl RemoteFs for Sftp {
    fn mkdir(&mut self, path: &str) -> Result<(), RemoteError> {
        self.rt.block_on(async {
            if let Err(e) = self.sftp.create_dir(path).await {
                // Fine if it already exists.
                if self.sftp.metadata(path).await.map(|m| m.is_dir()).unwrap_or(false) {
                    return Ok(());
                }
                return Err(sftp_err(&format!("Could not create {path}"), e));
            }
            Ok(())
        })
    }

    /// Uploads to a temporary name and renames it into place, so visitors never get a half file.
    fn put(&mut self, path: &str, data: &[u8]) -> Result<(), RemoteError> {
        let tmp = format!("{path}.wc-upload");
        self.rt.block_on(async {
            self.sftp.write(tmp.as_str(), data).await.map_err(|e| sftp_err(&format!("Upload of {path} failed"), e))?;
            match self.sftp.posix_rename(tmp.as_str(), path).await {
                Ok(true) => return Ok(()),
                Ok(false) | Err(_) => {}
            }
            // Plain SFTP rename refuses to overwrite.
            let _ = self.sftp.remove_file(path).await;
            self.sftp.rename(tmp.as_str(), path).await.map_err(|e| sftp_err(&format!("Upload of {path} failed"), e))
        })
    }

    fn quit(self: Box<Self>) {
        let me = *self;
        me.rt.block_on(async {
            let _ = me.sftp.close().await;
            let _ = me.handle.disconnect(russh::Disconnect::ByApplication, "", "en").await;
        });
    }
}
