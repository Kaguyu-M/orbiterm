//! SSH agent support, like MobaXterm's MobAgent / Pageant integration:
//!
//! - an internal agent: private keys loaded (and decrypted) in this process for the
//!   lifetime of Orbiterm, never written anywhere;
//! - the system agent: OpenSSH agent (named pipe) or Pageant on Windows, `SSH_AUTH_SOCK`
//!   elsewhere;
//! - authentication with the keys of both agents (before asking for a password);
//! - agent forwarding: forwarded channels are answered by [`serve`], which offers the internal
//!   keys and relays everything else to the system agent.

use std::sync::{Arc, RwLock};

use russh::keys::agent::AgentIdentity;
use russh::keys::agent::client::{AgentClient, AgentStream};
use russh::keys::ssh_encoding::Encode;
use russh::keys::{Algorithm, Certificate, HashAlg, PrivateKey, PublicKey};
use serde::Serialize;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::error::{AppError, AppResult};

const FAILURE: u8 = 5;
const REQUEST_IDENTITIES: u8 = 11;
const IDENTITIES_ANSWER: u8 = 12;
const SIGN_REQUEST: u8 = 13;
const SIGN_RESPONSE: u8 = 14;
const MAX_FRAME: usize = 256 * 1024;

struct Loaded {
    key: Arc<PrivateKey>,
    /// OpenSSH certificate of the key (`<file>-cert.pub`), offered before the bare key
    cert: Option<Certificate>,
    source: String,
}

/// Keys of the internal agent.
static KEYS: RwLock<Vec<Loaded>> = RwLock::new(Vec::new());

#[derive(Serialize, Clone, Debug)]
pub struct AgentKey {
    pub fingerprint: String,
    pub algorithm: String,
    pub comment: String,
    /// file the key was loaded from ("" for keys of the system agent)
    pub source: String,
    /// true: internal agent, false: system agent
    pub internal: bool,
    /// FIDO2 security key (signing needs a touch)
    pub security_key: bool,
    /// an OpenSSH certificate comes with the key: its validity ("" = none)
    pub certificate: String,
}

fn info(key: &PublicKey, comment: &str, source: &str, internal: bool) -> AgentKey {
    AgentKey {
        fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
        algorithm: key.algorithm().to_string(),
        comment: comment.to_string(),
        source: source.to_string(),
        internal,
        security_key: crate::fido::is_sk(&key.algorithm()),
        certificate: String::new(),
    }
}

/// "valable jusqu'au …" / why it cannot be used.
fn cert_summary(cert: &Certificate) -> String {
    if let Some(problem) = crate::ssh::certificate_problem(cert) {
        return problem;
    }
    if cert.valid_before() == u64::MAX {
        return tr!("certificat sans date de fin", "certificate without an end date");
    }
    let end = chrono::DateTime::from_timestamp(cert.valid_before().min(i64::MAX as u64) as i64, 0)
        .map(|d| d.with_timezone(&chrono::Local).format("%d/%m/%Y %H:%M").to_string())
        .unwrap_or_default();
    format!("certificat valable jusqu'au {end}")
}

/// Adds a key to the internal agent (replaces the same key loaded before).
pub fn add(key: PrivateKey, source: &str) -> AgentKey {
    add_with_cert(key, None, source)
}

/// Adds a key and its certificate to the internal agent.
pub fn add_with_cert(key: PrivateKey, cert: Option<Certificate>, source: &str) -> AgentKey {
    let mut i = info(key.public_key(), key.comment().as_ref(), source, true);
    if let Some(c) = &cert {
        i.certificate = cert_summary(c);
    }
    let mut keys = KEYS.write().unwrap_or_else(|e| e.into_inner());
    keys.retain(|l| l.key.public_key().key_data() != key.public_key().key_data());
    keys.push(Loaded { key: Arc::new(key), cert, source: source.to_string() });
    i
}

pub fn remove(fingerprint: &str) {
    KEYS.write()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|l| l.key.fingerprint(HashAlg::Sha256).to_string() != fingerprint);
}

pub fn clear() {
    KEYS.write().unwrap_or_else(|e| e.into_inner()).clear();
}

fn internal_keys() -> Vec<Arc<PrivateKey>> {
    KEYS.read().unwrap_or_else(|e| e.into_inner()).iter().map(|l| l.key.clone()).collect()
}

/// Identities of the internal agent: each certificate just before its key.
fn internal_identities() -> Vec<AgentIdentity> {
    let keys = KEYS.read().unwrap_or_else(|e| e.into_inner());
    let mut out = Vec::new();
    for l in keys.iter() {
        let comment = l.key.comment().to_string();
        if let Some(c) = &l.cert {
            out.push(AgentIdentity::Certificate { certificate: c.clone(), comment: comment.clone() });
        }
        out.push(AgentIdentity::PublicKey { key: l.key.public_key().clone(), comment });
    }
    out
}

/// Wire form of an identity (to compare them).
fn id_blob(id: &AgentIdentity) -> Option<Vec<u8>> {
    match id {
        AgentIdentity::PublicKey { key, .. } => key.to_bytes().ok(),
        AgentIdentity::Certificate { certificate, .. } => certificate.encode_vec().ok(),
    }
}

/// The internal key behind an identity (a key, or a certificate of one).
fn internal_for(id: &AgentIdentity) -> Option<Arc<PrivateKey>> {
    let data = match id {
        AgentIdentity::PublicKey { key, .. } => key.key_data().clone(),
        AgentIdentity::Certificate { certificate, .. } => certificate.public_key().clone(),
    };
    internal_keys().into_iter().find(|k| *k.public_key().key_data() == data)
}

fn internal_list() -> Vec<AgentKey> {
    KEYS.read()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|l| {
            let mut i = info(l.key.public_key(), l.key.comment().as_ref(), &l.source, true);
            if let Some(c) = &l.cert {
                i.certificate = cert_summary(c);
            }
            i
        })
        .collect()
}

type Dyn = AgentClient<Box<dyn AgentStream + Send + Unpin + 'static>>;

/// Connection to the system agent, if one is running.
pub async fn system() -> Option<Dyn> {
    #[cfg(windows)]
    {
        if let Ok(Ok(c)) = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            AgentClient::connect_named_pipe(r"\\.\pipe\openssh-ssh-agent"),
        )
        .await
        {
            return Some(c.dynamic());
        }
        // connecting to Pageant always succeeds: check that it answers
        if let Ok(Ok(mut c)) = tokio::time::timeout(std::time::Duration::from_secs(2), AgentClient::connect_pageant()).await
            && let Ok(Ok(_)) = tokio::time::timeout(std::time::Duration::from_secs(2), c.request_identities()).await
        {
            return Some(c.dynamic());
        }
        None
    }
    #[cfg(unix)]
    {
        match tokio::time::timeout(std::time::Duration::from_secs(2), AgentClient::connect_env()).await {
            Ok(Ok(c)) => Some(c.dynamic()),
            _ => None,
        }
    }
    #[cfg(not(any(windows, unix)))]
    None
}

/// Name of the system agent found (for the settings window).
pub async fn system_name() -> Option<String> {
    #[cfg(windows)]
    {
        if tokio::net::windows::named_pipe::ClientOptions::new().open(r"\\.\pipe\openssh-ssh-agent").is_ok() {
            return Some(tr!("agent OpenSSH de Windows", "Windows OpenSSH agent"));
        }
        system().await.map(|_| "Pageant".to_string())
    }
    #[cfg(not(windows))]
    {
        system().await.map(|_| tr!("agent SSH du système (SSH_AUTH_SOCK)", "system SSH agent (SSH_AUTH_SOCK)"))
    }
}

/// Keys of both agents.
pub async fn list() -> Vec<AgentKey> {
    let mut out = internal_list();
    if let Some(mut c) = system().await
        && let Ok(ids) = c.request_identities().await
    {
        for id in ids {
            match id {
                AgentIdentity::PublicKey { key, comment } => {
                    if !out.iter().any(|k| k.fingerprint == key.fingerprint(HashAlg::Sha256).to_string()) {
                        out.push(info(&key, &comment, "", false));
                    }
                }
                AgentIdentity::Certificate { certificate, comment } => {
                    let key = PublicKey::from(certificate.public_key().clone());
                    let fp = key.fingerprint(HashAlg::Sha256).to_string();
                    match out.iter_mut().find(|k| k.fingerprint == fp) {
                        Some(k) => k.certificate = cert_summary(&certificate),
                        None => {
                            let mut i = info(&key, &comment, "", false);
                            i.certificate = cert_summary(&certificate);
                            out.push(i);
                        }
                    }
                }
            }
        }
    }
    out
}

/// True when one of the agents holds at least one key.
pub async fn has_keys() -> bool {
    if !internal_keys().is_empty() {
        return true;
    }
    match system().await {
        Some(mut c) => c.request_identities().await.is_ok_and(|ids| !ids.is_empty()),
        None => false,
    }
}

/// SSH signature (as the agent protocol and russh expect it) of `data` with an internal key;
/// a security key is asked off the async threads (it waits for a touch).
async fn sign_async(key: Arc<PrivateKey>, hash: Option<HashAlg>, data: Vec<u8>) -> AppResult<Vec<u8>> {
    if crate::fido::is_sk(&key.algorithm()) {
        return tokio::task::spawn_blocking(move || sign(&key, hash, &data))
            .await
            .map_err(|e| AppError::Ssh(e.to_string()))?;
    }
    sign(&key, hash, &data)
}

pub(crate) fn sign(key: &PrivateKey, hash: Option<HashAlg>, data: &[u8]) -> AppResult<Vec<u8>> {
    use russh::keys::signature::Signer;
    if let Some(sk) = crate::fido::SkKey::from_private(key) {
        return crate::fido::sign(&sk, data);
    }
    let sig: russh::keys::ssh_key::Signature = match key.key_data() {
        russh::keys::ssh_key::private::KeypairData::Rsa(rsa) => {
            Signer::try_sign(&(rsa, hash), data).map_err(|e| AppError::Ssh(e.to_string()))?
        }
        _ => Signer::try_sign(key, data).map_err(|e| AppError::Ssh(e.to_string()))?,
    };
    let mut blob = Vec::new();
    sig.encode(&mut blob).map_err(|e| AppError::Ssh(e.to_string()))?;
    Ok(blob)
}

/// russh signer that uses the internal keys, or the system agent for its own keys.
struct Signer {
    system: Option<Dyn>,
}

impl russh::Signer for Signer {
    type Error = russh::AgentAuthError;

    async fn auth_sign(&mut self, id: &AgentIdentity, hash: Option<HashAlg>, mut to_sign: Vec<u8>) -> Result<Vec<u8>, Self::Error> {
        if let Some(k) = internal_for(id) {
            let blob = sign_async(k, hash, to_sign.clone()).await.map_err(|e| {
                log::warn!("agent Orbiterm : {e}");
                russh::keys::Error::AgentFailure
            })?;
            (blob.len() as u32).encode(&mut to_sign).map_err(russh::keys::Error::from)?;
            to_sign.extend_from_slice(&blob);
            return Ok(to_sign);
        }
        match self.system.as_mut() {
            Some(c) => Ok(c.sign_request(id, hash, to_sign).await?),
            None => Err(russh::keys::Error::AgentFailure.into()),
        }
    }
}

/// Tries every key of both agents. Ok(true) when the server accepted one.
pub async fn authenticate<H: russh::client::Handler>(
    handle: &mut russh::client::Handle<H>,
    user: &str,
) -> AppResult<russh::client::AuthResult> {
    use russh::client::AuthResult;
    let refused = || AuthResult::Failure { remaining_methods: russh::MethodSet::empty(), partial_success: false };
    let mut ids: Vec<AgentIdentity> = internal_identities();
    let mut system = system().await;
    if let Some(c) = system.as_mut()
        && let Ok(sys) = c.request_identities().await
    {
        for id in sys {
            if ids.iter().any(|i| id_blob(i) == id_blob(&id)) || (matches!(id, AgentIdentity::PublicKey { .. }) && internal_for(&id).is_some()) {
                continue;
            }
            ids.push(id);
        }
    }
    if ids.is_empty() {
        return Ok(refused());
    }
    let mut signer = Signer { system };
    let rsa_hash = handle.best_supported_rsa_hash().await.ok().flatten().flatten();
    for id in ids {
        let hash = if matches!(id.public_key().algorithm(), Algorithm::Rsa { .. }) { rsa_hash } else { None };
        let r = match &id {
            AgentIdentity::PublicKey { key, .. } => handle.authenticate_publickey_with(user, key.clone(), hash, &mut signer).await,
            AgentIdentity::Certificate { certificate, .. } => {
                handle.authenticate_certificate_with(user, certificate.clone(), hash, &mut signer).await
            }
        };
        match r {
            // accepted, possibly with a second factor still to give
            Ok(r @ (AuthResult::Success | AuthResult::Failure { partial_success: true, .. })) => return Ok(r),
            Ok(_) => {}
            // the agent declined (e.g. a locked key): try the next one
            Err(e) => log::debug!("agent : {e}"),
        }
    }
    Ok(refused())
}

// ---- agent protocol server (forwarded channels) ----

async fn read_frame<S: AsyncRead + Unpin>(s: &mut S) -> std::io::Result<Option<Vec<u8>>> {
    let mut len = [0u8; 4];
    match s.read_exact(&mut len).await {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let n = u32::from_be_bytes(len) as usize;
    if n == 0 || n > MAX_FRAME {
        return Err(std::io::Error::other("trame d'agent invalide"));
    }
    let mut buf = vec![0u8; n];
    s.read_exact(&mut buf).await?;
    Ok(Some(buf))
}

fn frame(body: &[u8]) -> Vec<u8> {
    let mut f = (body.len() as u32).to_be_bytes().to_vec();
    f.extend_from_slice(body);
    f
}

fn put_string(out: &mut Vec<u8>, b: &[u8]) {
    out.extend_from_slice(&(b.len() as u32).to_be_bytes());
    out.extend_from_slice(b);
}

fn get_string<'a>(r: &mut &'a [u8]) -> Option<&'a [u8]> {
    if r.len() < 4 {
        return None;
    }
    let n = u32::from_be_bytes([r[0], r[1], r[2], r[3]]) as usize;
    if r.len() < 4 + n {
        return None;
    }
    let s = &r[4..4 + n];
    *r = &r[4 + n..];
    Some(s)
}

/// Sends one raw request to the system agent and returns its raw reply.
async fn relay(system: &mut Option<Box<dyn AgentStream + Send + Unpin>>, body: &[u8]) -> Option<Vec<u8>> {
    let s = system.as_mut()?;
    if s.write_all(&frame(body)).await.is_err() {
        *system = None;
        return None;
    }
    match read_frame(s).await {
        Ok(Some(r)) => Some(r),
        _ => {
            *system = None;
            None
        }
    }
}

/// Answers one agent request.
async fn respond(body: &[u8], system: &mut Option<Box<dyn AgentStream + Send + Unpin>>) -> Vec<u8> {
    match body.first() {
        Some(&REQUEST_IDENTITIES) => {
            let mut entries: Vec<(Vec<u8>, String)> = internal_identities()
                .iter()
                .filter_map(|id| Some((id_blob(id)?, id.comment().to_string())))
                .collect();
            // add the system agent's identities
            if let Some(r) = relay(system, &[REQUEST_IDENTITIES]).await
                && r.first() == Some(&IDENTITIES_ANSWER)
                && r.len() >= 5
            {
                let n = u32::from_be_bytes([r[1], r[2], r[3], r[4]]);
                let mut rest = &r[5..];
                for _ in 0..n {
                    let (Some(blob), Some(comment)) = (get_string(&mut rest), get_string(&mut rest)) else { break };
                    if !entries.iter().any(|(b, _)| b == blob) {
                        entries.push((blob.to_vec(), String::from_utf8_lossy(comment).into_owned()));
                    }
                }
            }
            let mut out = vec![IDENTITIES_ANSWER];
            out.extend_from_slice(&(entries.len() as u32).to_be_bytes());
            for (blob, comment) in entries {
                put_string(&mut out, &blob);
                put_string(&mut out, comment.as_bytes());
            }
            out
        }
        Some(&SIGN_REQUEST) => {
            let mut r = &body[1..];
            let (Some(blob), Some(data)) = (get_string(&mut r), get_string(&mut r)) else { return vec![FAILURE] };
            let flags = if r.len() >= 4 { u32::from_be_bytes([r[0], r[1], r[2], r[3]]) } else { 0 };
            let internal = internal_identities()
                .into_iter()
                .find(|id| id_blob(id).as_deref() == Some(blob))
                .and_then(|id| internal_for(&id));
            if let Some(k) = internal {
                let hash = match flags {
                    f if f & 4 != 0 => Some(HashAlg::Sha512),
                    f if f & 2 != 0 => Some(HashAlg::Sha256),
                    _ => None,
                };
                match sign_async(k, hash, data.to_vec()).await {
                    Ok(sig) => {
                        let mut out = vec![SIGN_RESPONSE];
                        put_string(&mut out, &sig);
                        out
                    }
                    Err(_) => vec![FAILURE],
                }
            } else {
                relay(system, body).await.unwrap_or_else(|| vec![FAILURE])
            }
        }
        // adding / removing keys from a remote host is not allowed
        _ => vec![FAILURE],
    }
}

/// Serves the agent protocol on a stream (an agent channel opened by the server).
pub async fn serve<S: AsyncRead + AsyncWrite + Unpin>(mut s: S) {
    let mut system = system().await.map(|c| c.into_inner());
    while let Ok(Some(body)) = read_frame(&mut s).await {
        let reply = respond(&body, &mut system).await;
        if s.write_all(&frame(&reply)).await.is_err() {
            break;
        }
    }
}

// ---- Tauri commands ----

#[derive(Serialize)]
pub struct AgentState {
    pub keys: Vec<AgentKey>,
    /// running system agent ("" when none)
    pub system: String,
}

#[tauri::command]
pub async fn agent_state() -> AgentState {
    AgentState { keys: list().await, system: system_name().await.unwrap_or_default() }
}

/// Loads a private key file into the internal agent.
#[tauri::command]
pub async fn agent_add(path: String, passphrase: Option<String>) -> AppResult<AgentKey> {
    let key = tokio::task::spawn_blocking({
        let path = path.clone();
        move || crate::keygen::load(std::path::Path::new(&path), passphrase.as_deref())
    })
    .await
    .map_err(|e| AppError::Conn(e.to_string()))??;
    let cert = crate::ssh::certificate_for(None, std::path::Path::new(&path), &key)?;
    Ok(add_with_cert(key, cert, &path))
}

#[tauri::command]
pub fn agent_remove(fingerprint: String) {
    remove(&fingerprint);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn protocol_with_internal_keys() {
        let k = crate::keygen::generate("ed25519", "agent@test").unwrap();
        let r = crate::keygen::generate("rsa2048", "rsa@test").unwrap();
        let pk = k.public_key().clone();
        add(k, "mem");
        add(r.clone(), "mem");
        // a client talking to serve() over an in-memory pipe
        let (a, b) = tokio::io::duplex(64 * 1024);
        tokio::spawn(serve(b));
        let mut client = AgentClient::connect(a);
        let ids = client.request_identities().await.unwrap();
        assert!(ids.iter().any(|i| matches!(i, AgentIdentity::PublicKey { key, comment } if key.key_data() == pk.key_data() && comment == "agent@test")));
        for (id, hash) in [
            (AgentIdentity::PublicKey { key: pk.clone(), comment: String::new() }, None),
            (AgentIdentity::PublicKey { key: r.public_key().clone(), comment: String::new() }, Some(HashAlg::Sha512)),
        ] {
            let data = b"donnees a signer".to_vec();
            let signed = client.sign_request(&id, hash, data.clone()).await.expect("signature");
            // russh appends string(signature blob) to the data
            let mut rest = &signed[data.len()..];
            let blob = get_string(&mut rest).unwrap();
            let sig = russh::keys::ssh_key::Signature::try_from(blob).unwrap();
            let AgentIdentity::PublicKey { key, .. } = &id else { unreachable!() };
            russh::keys::signature::Verifier::verify(key, &data, &sig).expect("valid signature");
        }
        remove(&pk.fingerprint(HashAlg::Sha256).to_string());
        assert!(!internal_list().iter().any(|i| i.comment == "agent@test"));
        clear();
    }
}

#[cfg(test)]
mod cert_tests {
    use super::*;
    use russh::keys::ssh_key::certificate::{Builder, CertType};

    pub fn certify(key: &PrivateKey, ca: &PrivateKey, after: u64, before: u64) -> Certificate {
        let mut b = Builder::new([9u8; 16].to_vec(), key.public_key().key_data().clone(), after, before).unwrap();
        b.serial(1).unwrap().key_id("test").unwrap().cert_type(CertType::User).unwrap().valid_principal("moi").unwrap();
        b.sign(ca).unwrap()
    }

    #[tokio::test]
    async fn certificates_and_security_keys_through_the_agent() {
        crate::fido::set_authenticator(Some(crate::fido::soft::authenticator));
        let ca = crate::keygen::generate("ed25519", "ca").unwrap();
        let k = crate::keygen::generate("ed25519", "certifiee@test").unwrap();
        let cert = certify(&k, &ca, 0, u64::MAX);
        let sk = crate::fido::soft::key([3; 32], "ssh:", crate::fido::FLAG_USER_PRESENCE, "fido@test");
        let ki = add_with_cert(k.clone(), Some(cert.clone()), "mem");
        assert_eq!(ki.certificate, "certificat sans date de fin");
        assert!(add(sk.clone(), "mem").security_key);
        let (a, b) = tokio::io::duplex(64 * 1024);
        tokio::spawn(serve(b));
        let mut client = AgentClient::connect(a);
        let ids = client.request_identities().await.unwrap();
        assert!(ids.iter().any(|i| matches!(i, AgentIdentity::Certificate { certificate, .. } if certificate == &cert)));
        for id in [
            AgentIdentity::Certificate { certificate: cert.clone(), comment: String::new() },
            AgentIdentity::PublicKey { key: sk.public_key().clone(), comment: String::new() },
        ] {
            let data = b"a signer".to_vec();
            let signed = client.sign_request(&id, None, data.clone()).await.expect("signature");
            let mut rest = &signed[data.len()..];
            let blob = get_string(&mut rest).unwrap();
            let sig = russh::keys::ssh_key::Signature::try_from(blob).unwrap();
            russh::keys::signature::Verifier::verify(id.public_key().as_ref(), &data, &sig).expect("valid signature");
        }
        remove(&k.fingerprint(HashAlg::Sha256).to_string());
        remove(&sk.fingerprint(HashAlg::Sha256).to_string());
    }

    #[test]
    fn certificate_files_are_found_and_checked() {
        let dir = tempfile::tempdir().unwrap();
        let ca = crate::keygen::generate("ed25519", "ca").unwrap();
        let k = crate::keygen::generate("ed25519", "k").unwrap();
        let other = crate::keygen::generate("ed25519", "autre").unwrap();
        let key_path = dir.path().join("id_test");
        assert_eq!(crate::ssh::cert_path(&key_path), dir.path().join("id_test-cert.pub"));
        assert_eq!(crate::ssh::cert_path(&dir.path().join("cle.ppk")), dir.path().join("cle-cert.pub"));
        // no certificate next to the key
        assert!(crate::ssh::certificate_for(None, &key_path, &k).unwrap().is_none());
        let cert = certify(&k, &ca, 0, u64::MAX);
        std::fs::write(dir.path().join("id_test-cert.pub"), cert.to_openssh().unwrap()).unwrap();
        assert_eq!(crate::ssh::certificate_for(None, &key_path, &k).unwrap(), Some(cert.clone()));
        // a stale automatic one is ignored, an explicit one is an error
        assert!(crate::ssh::certificate_for(None, &key_path, &other).unwrap().is_none());
        assert!(crate::ssh::certificate_for(Some(&dir.path().join("id_test-cert.pub")), &key_path, &other).is_err());
        // validity
        assert!(crate::ssh::certificate_problem(&cert).is_none());
        let old = certify(&k, &ca, 0, 1_000_000_000);
        assert!(crate::ssh::certificate_problem(&old).unwrap().contains("a expiré le"));
        let later = certify(&k, &ca, u64::MAX - 1, u64::MAX);
        assert!(crate::ssh::certificate_problem(&later).unwrap().contains("qu'à partir du"));
    }
}
