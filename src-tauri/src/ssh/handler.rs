//! Client side of the SSH protocol: host key check, forwarded and X11 channels, timeouts.

use super::*;

#[derive(Clone)]
pub(super) struct X11Fwd {
    pub(super) target: XTarget,
    pub(super) fake: Vec<u8>,
    pub(super) real: Option<Vec<u8>>,
}

/// State shared between the connection and its handler (server-initiated channels).
#[derive(Default)]
pub(super) struct Shared {
    /// remote forwardings: port on the server -> local destination
    pub(super) remote: StdMutex<HashMap<u32, (String, u16)>>,
    pub(super) x11: StdMutex<Option<X11Fwd>>,
    /// agent forwarding requested for this connection
    pub(super) agent_forward: std::sync::atomic::AtomicBool,
}

pub struct ClientHandler {
    pub(super) host: String,
    pub(super) port: u16,
    pub(super) known_hosts: PathBuf,
    pub(super) prompter: HostKeyPrompter,
    /// Set when the user refused the key, to report a precise error.
    pub(super) rejected: Arc<std::sync::atomic::AtomicBool>,
    pub(super) shared: Arc<Shared>,
    /// pauses the handshake deadline while the user answers the host-key question
    pub(super) waiting: Arc<Waiting>,
}

/// Time to reach the server (TCP connect, or the channel through a jump host).
pub(super) const REACH_TIMEOUT: Duration = Duration::from_secs(15);
/// Silence allowed during the key exchange, not counting the time spent on a question.
pub(super) const HANDSHAKE_IDLE: Duration = Duration::from_secs(30);
/// Silence allowed during authentication, not counting the time spent on a two-factor question.
pub(super) const AUTH_TIMEOUT: Duration = Duration::from_secs(90);

/// Tracks whether a question is on screen and when the last one was answered.
pub struct Waiting {
    pub(super) asking: std::sync::atomic::AtomicBool,
    pub(super) since: std::sync::Mutex<std::time::Instant>,
}

impl Waiting {
    pub(super) fn new() -> Self {
        Waiting { asking: false.into(), since: std::sync::Mutex::new(std::time::Instant::now()) }
    }
    fn expired(&self, limit: Duration) -> bool {
        !self.asking.load(std::sync::atomic::Ordering::SeqCst)
            && self.since.lock().unwrap_or_else(|e| e.into_inner()).elapsed() > limit
    }
}

/// Runs `fut` until it ends or stays silent for longer than `limit` (time spent on a question excluded).
pub(super) async fn idle_deadline<F: std::future::Future>(fut: F, waiting: &Waiting, limit: Duration) -> Option<F::Output> {
    tokio::pin!(fut);
    loop {
        tokio::select! {
            r = &mut fut => return Some(r),
            _ = tokio::time::sleep(Duration::from_millis(250)) => {
                if waiting.expired(limit) {
                    return None;
                }
            }
        }
    }
}

fn extract_key(k: &PublicKeyOrCertificate) -> PublicKey {
    match k {
        PublicKeyOrCertificate::PublicKey { key, .. } => key.clone(),
        PublicKeyOrCertificate::Certificate(c) => PublicKey::from(c.public_key().clone()),
    }
}

impl client::Handler for ClientHandler {
    type Error = russh::Error;

    async fn check_server_key(&mut self, server_key: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        let key = extract_key(server_key);
        let status = match known_hosts::check(&self.known_hosts, &self.host, self.port, &key) {
            Ok(s) => s,
            Err(e) => {
                log::warn!("known_hosts check failed: {e}");
                HostKeyStatus::Unknown
            }
        };
        if status == HostKeyStatus::Known {
            return Ok(true);
        }
        let question = HostKeyQuestion {
            host: self.host.clone(),
            port: self.port,
            algorithm: key.algorithm().to_string(),
            fingerprint: known_hosts::fingerprint(&key),
            status,
        };
        self.waiting.asking.store(true, std::sync::atomic::Ordering::SeqCst);
        let accepted = (self.prompter)(question).await;
        *self.waiting.since.lock().unwrap_or_else(|e| e.into_inner()) = std::time::Instant::now();
        self.waiting.asking.store(false, std::sync::atomic::Ordering::SeqCst);
        if !accepted {
            self.rejected.store(true, std::sync::atomic::Ordering::SeqCst);
            return Ok(false);
        }
        let replace = status == HostKeyStatus::Changed;
        if let Err(e) = known_hosts::learn(&self.known_hosts, &self.host, self.port, &key, replace) {
            log::warn!("could not record host key: {e}");
        }
        Ok(true)
    }

    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: Channel<Msg>,
        _connected_address: &str,
        connected_port: u32,
        _originator_address: &str,
        _originator_port: u32,
        reply: ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        let target = self.shared.remote.lock().unwrap().get(&connected_port).cloned();
        match target {
            Some((host, port)) => match forward::connect_local(&host, port).await {
                Ok(tcp) => {
                    reply.accept().await;
                    tokio::spawn(forward::pump(channel, tcp));
                }
                Err(e) => {
                    log::warn!("remote forward -> {host}:{port}: {e}");
                    reply.reject(ChannelOpenFailure::ConnectFailed).await;
                }
            },
            None => reply.reject(ChannelOpenFailure::AdministrativelyProhibited).await,
        }
        Ok(())
    }

    async fn server_channel_open_agent_forward(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        if self.shared.agent_forward.load(std::sync::atomic::Ordering::Relaxed) {
            reply.accept().await;
            tokio::spawn(crate::agent::serve(channel.into_stream()));
        } else {
            reply.reject(ChannelOpenFailure::AdministrativelyProhibited).await;
        }
        Ok(())
    }

    async fn server_channel_open_x11(
        &mut self,
        channel: Channel<Msg>,
        _originator_address: &str,
        _originator_port: u32,
        reply: ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        let fwd = self.shared.x11.lock().unwrap().clone();
        match fwd {
            Some(f) => {
                reply.accept().await;
                tokio::spawn(x11_pump(channel, f));
            }
            None => reply.reject(ChannelOpenFailure::AdministrativelyProhibited).await,
        }
        Ok(())
    }
}

/// Delivers one forwarded X11 connection to the local X server, after replacing
/// the fake authentication cookie.
async fn x11_pump(channel: Channel<Msg>, f: X11Fwd) {
    let mut remote = channel.into_stream();
    let mut buf = Vec::with_capacity(256);
    let mut tmp = [0u8; 1024];
    let setup = loop {
        match x11::rewrite_setup(&buf, &f.fake, f.real.as_deref()) {
            Some(Ok(v)) => break v,
            Some(Err(())) => {
                log::warn!("X11: wrong authentication cookie, connection dropped");
                return;
            }
            None => match remote.read(&mut tmp).await {
                Ok(0) | Err(_) => return,
                Ok(n) => buf.extend_from_slice(&tmp[..n]),
            },
        }
        if buf.len() > 64 * 1024 {
            return;
        }
    };
    let result = match &f.target {
        XTarget::Tcp { host, port } => match forward::connect_local(host, *port).await {
            Ok(mut local) => {
                if local.write_all(&setup).await.is_ok() {
                    let _ = tokio::io::copy_bidirectional(&mut local, &mut remote).await;
                }
                Ok(())
            }
            Err(e) => Err(e),
        },
        #[cfg(unix)]
        XTarget::Unix(path) => match tokio::net::UnixStream::connect(path).await {
            Ok(mut local) => {
                if local.write_all(&setup).await.is_ok() {
                    let _ = tokio::io::copy_bidirectional(&mut local, &mut remote).await;
                }
                Ok(())
            }
            Err(e) => Err(e),
        },
    };
    if let Err(e) = result {
        log::warn!("X11: local X server unreachable: {e}");
    }
    let _ = remote.shutdown().await;
}

pub(super) fn client_config(compression: bool, keepalive: u32) -> Arc<client::Config> {
    let mut cfg = client::Config {
        keepalive_interval: (keepalive > 0).then(|| Duration::from_secs(keepalive as u64)),
        keepalive_max: 3,
        ..Default::default()
    };
    if compression {
        cfg.preferred.compression = Cow::Borrowed(&[
            russh::compression::ZLIB_LEGACY,
            russh::compression::ZLIB,
            russh::compression::NONE,
        ]);
    }
    Arc::new(cfg)
}
