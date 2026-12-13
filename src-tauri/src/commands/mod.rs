//! Tauri commands = the API the UI calls with `invoke(...)`.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{Mutex, oneshot};

use crate::config::{AuthMethod, Folder, Forward, ForwardKind, Macro, Session, Store, Tunnel};
use crate::bundle;
use crate::editor;
use crate::importer;
use crate::error::{AppError, AppResult};
use crate::secrets;
use crate::scp;
use crate::sftp::{self, Entry};
use crate::pty::{self, LocalShell, PtyConnection, PtySpawn};
use crate::serial::SerialConnection;
use crate::forward;
use crate::ssh::{
    ActiveForward, AuthPrompter, AuthQuestion, CloseSink, ConnectParams, Credentials, DataSink, HostKeyPrompter, HostKeyQuestion,
    JumpParams, ShellMode,
    SshConnection,
};
use crate::x11;
use crate::ftp::{FtpConnection, FtpParams, FtpTls};
use crate::rdp::{self, ExternalProcess, RdpOptions};
use crate::rdp_client::{self, RdpParams};
use crate::telnet::{Mode, TcpTermConnection};
use crate::terminal::Conn;
use crate::vnc::VncBridge;

/// Two-factor questions on screen, by request id: the answers (None = cancelled) go back here.
pub type AuthWaiters = Arc<Mutex<HashMap<String, oneshot::Sender<Option<Vec<String>>>>>>;

pub struct AppState {
    pub config_dir: PathBuf,
    pub store: Mutex<Store>,
    pub conns: Mutex<HashMap<String, Conn>>,
    pub hostkey_waiters: Arc<Mutex<HashMap<String, oneshot::Sender<bool>>>>,
    /// two-factor SSH questions waiting for the user's answers
    pub auth_waiters: AuthWaiters,
    /// running standalone tunnels (tunnel manager), by tunnel id
    pub tunnels: Mutex<HashMap<String, Arc<SshConnection>>>,
    /// SSH gateways of RDP / VNC tabs, by connection id (closed with the tab)
    pub gateways: Mutex<HashMap<String, Arc<SshConnection>>>,
    /// built-in HTTP / TFTP / FTP / SSH servers
    pub servers: crate::servers::ServerManager,
    /// system information of RDP tabs (SSH to the same host), by connection id
    pub monitors: Mutex<HashMap<String, MonitorSlot>>,
    /// session logs, by connection id (lines rendered by the terminal tab)
    pub logs: std::sync::Mutex<HashMap<String, Arc<crate::termlog::TermLog>>>,
    /// ~/.ssh/config as last read (its hosts are `store.linked`)
    pub ssh_config: std::sync::Mutex<crate::ssh_config::SshConfig>,
}

/// The OpenSSH configuration shown in the session tree: ~/.ssh/config, or the file named by
/// ORBITERM_SSH_CONFIG (tests; an empty value turns the live view off).
pub fn ssh_config_path() -> Option<PathBuf> {
    match std::env::var_os("ORBITERM_SSH_CONFIG") {
        Some(p) if p.is_empty() => None,
        Some(p) => Some(PathBuf::from(p)),
        None => directories::BaseDirs::new().map(|d| d.home_dir().join(".ssh").join("config")),
    }
}

fn home_dir() -> PathBuf {
    directories::BaseDirs::new().map(|d| d.home_dir().to_path_buf()).unwrap_or_default()
}

/// SSH access used to read the system information of an RDP host.
pub enum MonitorSlot {
    /// not tried yet: host and credentials of the RDP session
    Pending { host: String, username: String, password: String },
    Ready(Arc<SshConnection>),
    Unavailable(String),
}

/// Remote file access of a tab: SFTP (SSH sessions), shell + SCP (SSH without SFTP) or FTP.
pub enum Files {
    Sftp(Arc<russh_sftp::client::SftpSession>),
    Scp(Arc<SshConnection>),
    Ftp(Arc<FtpConnection>),
}

impl AppState {
    pub fn new(config_dir: PathBuf) -> AppResult<Self> {
        let mut store = Store::load(&config_dir)?;
        let ssh_config = match ssh_config_path() {
            Some(p) => crate::ssh_config::SshConfig::load(&p, &home_dir()),
            None => Default::default(),
        };
        store.linked = ssh_config.linked_sessions();
        Ok(Self {
            ssh_config: std::sync::Mutex::new(ssh_config),
            servers: crate::servers::ServerManager::new(config_dir.clone()),
            config_dir,
            store: Mutex::new(store),
            conns: Mutex::new(HashMap::new()),
            hostkey_waiters: Arc::new(Mutex::new(HashMap::new())),
            auth_waiters: Arc::new(Mutex::new(HashMap::new())),
            tunnels: Mutex::new(HashMap::new()),
            gateways: Mutex::new(HashMap::new()),
            monitors: Mutex::new(HashMap::new()),
            logs: std::sync::Mutex::new(HashMap::new()),
        })
    }

    /// Reads ~/.ssh/config again when it (or a file it includes) changed. True if the hosts
    /// shown changed.
    pub async fn refresh_ssh_config(&self) -> bool {
        let Some(path) = ssh_config_path() else { return false };
        let fresh = {
            let mut cur = self.ssh_config.lock().unwrap_or_else(|e| e.into_inner());
            if !cur.changed() {
                return false;
            }
            *cur = crate::ssh_config::SshConfig::load(&path, &home_dir());
            cur.linked_sessions()
        };
        let mut store = self.store.lock().await;
        let changed = store.linked != fresh;
        store.linked = fresh;
        changed
    }

    async fn files(&self, id: &str) -> AppResult<Files> {
        match self.conn(id).await? {
            Conn::Ssh(c) => Ok(match c.sftp_opt().await? {
                Some(s) => Files::Sftp(s),
                None => Files::Scp(c),
            }),
            Conn::Ftp(f) => Ok(Files::Ftp(f)),
            _ => Err(AppError::Unsupported(tr!("pas d'accès aux fichiers pour cette session", "no file access for this session"))),
        }
    }

    async fn conn(&self, id: &str) -> AppResult<Conn> {
        self.conns.lock().await.get(id).cloned().ok_or_else(|| AppError::NotFound(id.into()))
    }

    async fn ssh(&self, id: &str) -> AppResult<Arc<SshConnection>> {
        self.conn(id).await?.ssh()
    }
}


mod connect;
mod files;
mod local;
mod sessions;
mod system;
mod tunnels;
mod views;

pub use connect::*;
pub use files::*;
pub use local::*;
pub use sessions::*;
pub use system::*;
pub use tunnels::*;
pub use views::*;
