//! Error type shared by every backend module.
//!
//! Errors are serialized to the UI as `{ kind, message }` so the frontend can react to
//! specific situations (e.g. ask for a password when `kind == "need_password"`).

use serde::{Serialize, Serializer};

#[derive(Debug)]
pub enum AppError {
    NeedPassword,
    NeedPassphrase,
    AuthFailed,
    NeedJumpPassword,
    JumpAuthFailed,
    /// password of the rebound n° index + 1 of a chain (0 is NeedJumpPassword)
    NeedHopPassword(usize),
    HopAuthFailed(usize),
    HostKeyRejected,
    Timeout,
    NotFound(String),
    InvalidPath(String),
    Config(String),
    Keyring(String),
    Ssh(String),
    Sftp(String),
    Conn(String),
    Unsupported(String),
    /// the destination of a transfer is already there (the interface may ask to replace it)
    Exists(String),
    Io(std::io::Error),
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

    /// The text in French (the default language).
    fn french(&self) -> String {
        match self {
            AppError::NeedPassword => "Mot de passe requis".into(),
            AppError::NeedPassphrase => "Passphrase de la clé privée requise".into(),
            AppError::AuthFailed => "Authentification refusée par le serveur".into(),
            AppError::NeedJumpPassword => "Mot de passe du rebond SSH requis".into(),
            AppError::JumpAuthFailed => "Authentification refusée par le rebond SSH".into(),
            AppError::NeedHopPassword(i) => format!("Mot de passe du rebond SSH n° {} requis", i + 1),
            AppError::HopAuthFailed(i) => format!("Authentification refusée par le rebond SSH n° {}", i + 1),
            AppError::HostKeyRejected => "Clé d'hôte refusée".into(),
            AppError::Timeout => "Délai de connexion dépassé".into(),
            AppError::NotFound(v) => format!("Session introuvable : {v}"),
            AppError::InvalidPath(v) => format!("Chemin invalide : {v}"),
            AppError::Config(v) => format!("Configuration : {v}"),
            AppError::Keyring(v) => format!("Trousseau système : {v}"),
            AppError::Ssh(v) => format!("SSH : {v}"),
            AppError::Sftp(v) => format!("SFTP : {v}"),
            AppError::Conn(v) => v.clone(),
            AppError::Unsupported(v) => format!("Non pris en charge : {v}"),
            AppError::Exists(v) => format!("{v} existe déjà"),
            AppError::Io(v) => format!("E/S : {v}"),
        }
    }

    /// The text in the language of the interface (also the Display of the error).
    pub fn message(&self) -> String {
        if !crate::i18n::en() {
            return self.french();
        }
        match self {
            AppError::NeedPassword => "Password required".into(),
            AppError::NeedPassphrase => "Private key passphrase required".into(),
            AppError::AuthFailed => "Authentication refused by the server".into(),
            AppError::NeedJumpPassword => "SSH jump host password required".into(),
            AppError::JumpAuthFailed => "Authentication refused by the SSH jump host".into(),
            AppError::NeedHopPassword(i) => format!("Password of SSH jump host {} required", i + 1),
            AppError::HopAuthFailed(i) => format!("Authentication refused by SSH jump host {}", i + 1),
            AppError::HostKeyRejected => "Host key refused".into(),
            AppError::Timeout => "Connection timed out".into(),
            AppError::NotFound(s) => format!("Session not found: {s}"),
            AppError::InvalidPath(s) => format!("Invalid path: {s}"),
            AppError::Config(s) => format!("Configuration: {s}"),
            AppError::Keyring(s) => format!("System keyring: {s}"),
            AppError::Ssh(s) => format!("SSH: {s}"),
            AppError::Sftp(s) => format!("SFTP: {s}"),
            AppError::Conn(s) => s.clone(),
            AppError::Unsupported(s) => format!("Not supported: {s}"),
            AppError::Exists(s) => format!("{s} already exists"),
            AppError::Io(e) => format!("I/O: {e}"),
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

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for AppError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            AppError::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        AppError::Io(e)
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut st = s.serialize_struct("AppError", 3)?;
        st.serialize_field("kind", self.kind())?;
        st.serialize_field("message", &self.message())?;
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
