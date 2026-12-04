//! Error type shared by every backend module.
//!
//! Errors are serialized to the UI as `{ kind, message }` so the frontend can react to
//! specific situations (e.g. ask for a password when `kind == "need_password"`).

use serde::{Serialize, Serializer};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Mot de passe requis")]
    NeedPassword,
    #[error("Passphrase de la clé privée requise")]
    NeedPassphrase,
    #[error("Authentification refusée par le serveur")]
    AuthFailed,
    #[error("Mot de passe du rebond SSH requis")]
    NeedJumpPassword,
    #[error("Authentification refusée par le rebond SSH")]
    JumpAuthFailed,
    /// password of the rebound n° index + 1 of a chain (0 is NeedJumpPassword)
    #[error("Mot de passe du rebond SSH n° {} requis", .0 + 1)]
    NeedHopPassword(usize),
    #[error("Authentification refusée par le rebond SSH n° {}", .0 + 1)]
    HopAuthFailed(usize),
    #[error("Clé d'hôte refusée")]
    HostKeyRejected,
    #[error("Délai de connexion dépassé")]
    Timeout,
    #[error("Session introuvable : {0}")]
    NotFound(String),
    #[error("Chemin invalide : {0}")]
    InvalidPath(String),
    #[error("Configuration : {0}")]
    Config(String),
    #[error("Trousseau système : {0}")]
    Keyring(String),
    #[error("SSH : {0}")]
    Ssh(String),
    #[error("SFTP : {0}")]
    Sftp(String),
    #[error("{0}")]
    Conn(String),
    #[error("Non pris en charge : {0}")]
    Unsupported(String),
    /// the destination of a transfer is already there (the interface may ask to replace it)
    #[error("{0} existe déjà")]
    Exists(String),
    #[error("E/S : {0}")]
    Io(#[from] std::io::Error),
}

impl AppError {
    pub fn kind(&self) -> &'static str {
        match self {
            AppError::NeedPassword => "need_password",
            AppError::NeedPassphrase => "need_passphrase",
            AppError::AuthFailed => "auth_failed",
            AppError::NeedJumpPassword => "need_jump_password",
            AppError::JumpAuthFailed => "jump_auth_failed",
            AppError::NeedHopPassword(_) => "need_jump_password",
            AppError::HopAuthFailed(_) => "jump_auth_failed",
            AppError::HostKeyRejected => "hostkey_rejected",
            AppError::Timeout => "timeout",
            AppError::NotFound(_) => "not_found",
            AppError::InvalidPath(_) => "invalid_path",
            AppError::Config(_) => "config",
            AppError::Keyring(_) => "keyring",
            AppError::Ssh(_) => "ssh",
            AppError::Sftp(_) => "sftp",
            AppError::Conn(_) => "conn",
            AppError::Unsupported(_) => "unsupported",
            AppError::Exists(_) => "exists",
            AppError::Io(_) => "io",
        }
    }

    /// Index of the rebound concerned by a jump-host error, in the chain (0 = the first one).
    pub fn hop(&self) -> Option<usize> {
        match self {
            AppError::NeedJumpPassword | AppError::JumpAuthFailed => Some(0),
            AppError::NeedHopPassword(i) | AppError::HopAuthFailed(i) => Some(*i),
            _ => None,
        }
    }

    /// The jump-host error of the rebound `hop` (password refused / missing).
    pub fn need_hop_password(hop: usize) -> AppError {
        if hop == 0 { AppError::NeedJumpPassword } else { AppError::NeedHopPassword(hop) }
    }
    pub fn hop_auth_failed(hop: usize) -> AppError {
        if hop == 0 { AppError::JumpAuthFailed } else { AppError::HopAuthFailed(hop) }
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut st = s.serialize_struct("AppError", 3)?;
        st.serialize_field("kind", self.kind())?;
        st.serialize_field("message", &self.to_string())?;
        // which rebound of a chain is concerned (jump-host errors only)
        st.serialize_field("hop", &self.hop())?;
        st.end()
    }
}

impl From<russh::Error> for AppError {
    fn from(e: russh::Error) -> Self {
        AppError::Ssh(e.to_string())
    }
}

impl From<russh_sftp::client::error::Error> for AppError {
    fn from(e: russh_sftp::client::error::Error) -> Self {
        AppError::Sftp(e.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
