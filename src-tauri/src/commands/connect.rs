//! Opening a tab (SSH, local shell, serial, Telnet, RDP, VNC, FTP...) and its terminal I/O.

use super::*;

// ---------------------------------------------------------------- ssh

#[derive(Clone, Serialize)]
struct TermData {
    conn_id: String,
    data: String, // base64
}

#[derive(Clone, Serialize)]
struct TermClosed {
    conn_id: String,
    reason: String,
    /// normal end of session (the user quit), not an error
    ended: bool,
    /// lost connection (network, sleep): the tab may reconnect by itself
    lost: bool,
}

#[derive(Clone, Serialize)]
struct HostKeyPrompt {
    request_id: String,
    #[serde(flatten)]
    question: HostKeyQuestion,
}

#[derive(Deserialize)]
pub struct OpenArgs {
    /// The session to open. Saved sessions are re-read from the store when `id` is set;
    /// quick-connect / local terminals pass an unsaved session (empty id).
    pub session: Session,
    pub cols: u32,
    pub rows: u32,
    /// Password typed by the user (when not stored, or stored one was refused).
    pub password: Option<String>,
    pub passphrase: Option<String>,
    /// Store `password` in the keyring after a successful login.
    #[serde(default)]
    pub remember: bool,
    pub jump_password: Option<String>,
    /// passwords of the jump hosts n° 2 and next of a chain (key: index, 1 = second hop)
    #[serde(default)]
    pub hop_passwords: BTreeMap<usize, String>,
    /// display scale of the window in % (RDP: sent to the server)
    #[serde(default)]
    pub scale: Option<u32>,
}

impl OpenArgs {
    fn ssh_secrets(&self) -> SshSecrets {
        SshSecrets {
            password: self.password.clone(),
            passphrase: self.passphrase.clone(),
            jump_password: self.jump_password.clone(),
            hop_passwords: self.hop_passwords.clone(),
            remember: self.remember,
        }
    }
}

pub(super) fn make_prompter(app: AppHandle, waiters: Arc<Mutex<HashMap<String, oneshot::Sender<bool>>>>) -> HostKeyPrompter {
    Arc::new(move |question: HostKeyQuestion| {
        let app = app.clone();
        let waiters = waiters.clone();
        Box::pin(async move {
            let request_id = crate::config::new_id("hk");
            let (tx, rx) = oneshot::channel();
            waiters.lock().await.insert(request_id.clone(), tx);
            if app.emit("hostkey-prompt", HostKeyPrompt { request_id: request_id.clone(), question }).is_err() {
                waiters.lock().await.remove(&request_id);
                return false;
            }
            let answer = tokio::time::timeout(Duration::from_secs(280), rx).await;
            waiters.lock().await.remove(&request_id);
            matches!(answer, Ok(Ok(true)))
        })
    })
}

#[derive(Clone, Serialize)]
struct AuthPrompt {
    request_id: String,
    #[serde(flatten)]
    question: AuthQuestion,
}

/// Two-factor SSH login: the server's questions are shown in a dialog, the answers come
/// back through `auth_answer` (5 minutes to type a code sent by SMS or mail).
fn make_auth_prompter(app: AppHandle, waiters: AuthWaiters) -> AuthPrompter {
    Arc::new(move |question: AuthQuestion| {
        let app = app.clone();
        let waiters = waiters.clone();
        Box::pin(async move {
            let request_id = crate::config::new_id("auth");
            let (tx, rx) = oneshot::channel();
            waiters.lock().await.insert(request_id.clone(), tx);
            if app.emit("auth-prompt", AuthPrompt { request_id: request_id.clone(), question }).is_err() {
                waiters.lock().await.remove(&request_id);
                return None;
            }
            let answer = tokio::time::timeout(Duration::from_secs(300), rx).await;
            waiters.lock().await.remove(&request_id);
            if answer.is_err() {
                let _ = app.emit("auth-prompt-expired", request_id);
            }
            answer.ok().and_then(Result::ok).flatten()
        })
    })
}

fn sinks(app: &AppHandle, conn_id: &str, log: Option<Arc<crate::termlog::TermLog>>) -> (DataSink, CloseSink) {
    let (app_d, id_d) = (app.clone(), conn_id.to_string());
    let on_data: DataSink = Arc::new(move |bytes: Vec<u8>| {
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        let _ = app_d.emit("term-data", TermData { conn_id: id_d.clone(), data });
    });
    let (app_c, id_c) = (app.clone(), conn_id.to_string());
    let on_close: CloseSink = Arc::new(move |reason: String| {
        let (lost, reason) = crate::ssh::split_lost(reason);
        let (ended, reason) = crate::ssh::split_reason(reason);
        if let Some(l) = log.clone() {
            // the tab still sends its last lines: the file is closed a moment later
            let (app_l, id_l, why) = (app_c.clone(), id_c.clone(), reason.clone());
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(1500));
                l.close(&why);
                if let Ok(mut logs) = app_l.state::<AppState>().logs.lock() {
                    logs.remove(&id_l);
                }
            });
        }
        let _ = app_c.emit("term-closed", TermClosed { conn_id: id_c.clone(), reason, ended, lost });
    });
    (on_data, on_close)
}

fn clamp16(v: u32) -> u16 {
    v.clamp(1, u16::MAX as u32) as u16
}

/// The fastfetch-like summary of the system a local shell runs on (this computer, or a WSL
/// distribution), or None (mosh, custom programs elsewhere than Windows, failure).
fn local_summary(session: &Session, cols: u32) -> Option<String> {
    let script = crate::sysfetch::unix_script();
    let wsl = |distro: &str| {
        let mut a = vec![];
        if !distro.is_empty() {
            a.extend(["-d", distro]);
        }
        // -e: no shell in between ("--" would re-parse the script and break its quotes)
        a.extend(["-e", "sh", "-c", script]);
        crate::sysfetch::run_local("wsl.exe", &a)
    };
    let facts = match session.kind.as_str() {
        "wsl" => wsl(session.opt("distro"))?,
        "shell" => {
            let shells = pty::local_shells();
            let wanted = session.opt("shell");
            let custom = !session.opt("program").trim().is_empty();
            let sh = shells.iter().find(|s| s.id == wanted).or_else(|| shells.first());
            match sh {
                Some(sh) if !custom && sh.id.starts_with("wsl:") => wsl(&sh.id[4..])?,
                #[cfg(windows)]
                Some(sh) => crate::sysfetch::local_windows(if custom { session.opt("program") } else { &sh.label }),
                #[cfg(not(windows))]
                Some(_) => {
                    let mut f = crate::sysfetch::run_local("sh", &["-c", script])?;
                    if custom {
                        f.shell = session.opt("program").rsplit('/').next().unwrap_or_default().to_string();
                    }
                    f
                }
                None => return None,
            }
        }
        _ => return None,
    };
    Some(crate::sysfetch::render(&facts, cols))
}

/// Builds the local program to run for `shell`, `wsl` and `mosh` sessions.
fn pty_spec(session: &Session, cols: u32, rows: u32) -> AppResult<PtySpawn> {
    let (program, args) = match session.kind.as_str() {
        "shell" => {
            let custom = session.opt("program").trim();
            if !custom.is_empty() {
                (custom.to_string(), session.opt("args").split_whitespace().map(String::from).collect())
            } else {
                let shells = pty::local_shells();
                let wanted = session.opt("shell");
                let sh = shells
                    .iter()
                    .find(|s| s.id == wanted)
                    .or_else(|| shells.first())
                    .ok_or_else(|| AppError::Unsupported(tr!("aucun shell local trouvé", "no local shell found")))?;
                (sh.program.clone(), sh.args.clone())
            }
        }
        "wsl" => {
            let wsl = which::which("wsl.exe")
                .map_err(|_| AppError::Unsupported(tr!("WSL n'est pas installé sur ce poste", "WSL is not installed on this computer")))?;
            let mut args = vec![];
            let distro = session.opt("distro");
            if !distro.is_empty() {
                args.extend(["-d".to_string(), distro.to_string()]);
            }
            args.extend(["--cd".to_string(), "~".to_string()]);
            (wsl.to_string_lossy().into_owned(), args)
        }
        "mosh" => {
            let mosh = which::which("mosh").map_err(|_| {
                AppError::Unsupported(tr!("le client « mosh » est introuvable dans le PATH", "the “mosh” client is not in the PATH"))
            })?;
            let target = if session.username.is_empty() {
                session.host.clone()
            } else {
                format!("{}@{}", session.username, session.host)
            };
            let mut args = vec![];
            if session.port != 22 && session.port != 0 {
                args.push(format!("--ssh=ssh -p {}", session.port));
            }
            args.push(target);
            (mosh.to_string_lossy().into_owned(), args)
        }
        k => return Err(AppError::Unsupported(tr!("type de session « {k} »", "session type “{k}”"))),
    };
    let cwd = session.opt("cwd");
    Ok(PtySpawn {
        program,
        args,
        cwd: if cwd.is_empty() { None } else { Some(PathBuf::from(cwd)) },
        env: vec![],
        cols: clamp16(cols),
        rows: clamp16(rows),
    })
}

/// Secrets typed by the user for an SSH connection.
#[derive(Default)]
pub struct SshSecrets {
    pub password: Option<String>,
    pub passphrase: Option<String>,
    /// first jump host of the chain
    pub jump_password: Option<String>,
    /// jump hosts n° 2 and next of a chain, by index (1 = second hop)
    pub hop_passwords: BTreeMap<usize, String>,
    pub remember: bool,
}

impl SshSecrets {
    /// Password typed for hop `i` of the jump chain.
    fn hop_password(&self, i: usize) -> Option<String> {
        if i == 0 { self.jump_password.clone() } else { self.hop_passwords.get(&i).cloned() }
    }
}

/// The jump hosts of `session` (extra `jump_host`, a ProxyJump-like chain) with the
/// credentials of each one: the gateway key, or a password typed / from the keyring, or
/// the keys of the SSH agents. Asks (NeedJumpPassword / NeedHopPassword) for the first
/// hop without any of them.
async fn jump_chain(session: &Session, secrets_in: &SshSecrets, use_agent: bool) -> AppResult<Vec<JumpParams>> {
    let user = session.opt("jump_user").trim();
    let default_user = if user.is_empty() { session.username.trim() } else { user };
    let default_port = session.opt("jump_port").trim().parse().unwrap_or(22);
    let hops = crate::jumpchain::parse(session.opt("jump_host"), default_user, default_port)?;
    let saved = !session.id.is_empty() && session.remember_password;
    let key = session.opt("jump_key").trim();
    let mut out = Vec::with_capacity(hops.len());
    for (i, hop) in hops.into_iter().enumerate() {
        let credentials = if !key.is_empty() {
            Credentials::Key { path: PathBuf::from(key), passphrase: None, cert: None }
        } else {
            match secrets_in.hop_password(i) {
                Some(p) => Credentials::Password(p),
                None => match saved.then(|| secrets::saved_password(&crate::jumpchain::hop_account(&session.id, i))).flatten() {
                    Some(p) => Credentials::Password(p),
                    // the keys of the SSH agents may be enough (asked otherwise)
                    None if use_agent && crate::agent::has_keys().await => Credentials::Agent,
                    None => return Err(AppError::need_hop_password(i)),
                },
            }
        };
        out.push(JumpParams { host: hop.host, port: hop.port, username: hop.user, credentials });
    }
    Ok(out)
}

/// After a connection through jump hosts: keeps the typed hop passwords when asked to, and
/// turns the refusal of a stored one into a new question.
fn jump_outcome<T>(session: &Session, secrets_in: &SshSecrets, hops: usize, r: AppResult<T>) -> AppResult<T> {
    match r {
        Ok(v) => {
            if !session.id.is_empty() && session.remember_password && secrets_in.remember {
                for i in 0..hops {
                    if let Some(pw) = secrets_in.hop_password(i)
                        && let Err(e) = secrets::set_password(&crate::jumpchain::hop_account(&session.id, i), &pw)
                    {
                        log::warn!("keyring: {e}");
                    }
                }
            }
            Ok(v)
        }
        // a stored password that no longer works must be asked again
        Err(e)
            if e.kind() == "jump_auth_failed"
                && e.hop().is_some_and(|i| secrets_in.hop_password(i).is_none())
                && session.opt("jump_key").trim().is_empty() =>
        {
            Err(AppError::need_hop_password(e.hop().unwrap_or(0)))
        }
        Err(e) => Err(e),
    }
}

pub fn forward_label(f: &Forward, port: u16) -> String {
    let bind = forward::bind_addr(&f.bind_host);
    match f.kind {
        ForwardKind::Local => format!("local {bind}:{port} → {}:{}", f.dest_host, f.dest_port),
        ForwardKind::Remote => tr!(
            "distant {}:{port} → {}:{}",
            "remote {}:{port} → {}:{}",
            if f.bind_host.is_empty() { tr!("serveur", "server") } else { f.bind_host.clone() },
            f.dest_host,
            f.dest_port
        ),
        ForwardKind::Dynamic => format!("SOCKS {bind}:{port}"),
    }
}

/// Opens an SSH connection for `session` (credentials from the keyring or typed),
/// through its jump host and with X11 when configured.
#[allow(clippy::too_many_arguments)]
pub(super) async fn open_ssh(
    app: &AppHandle,
    state: &AppState,
    session: &Session,
    secrets_in: &SshSecrets,
    mode: ShellMode,
    cols: u32,
    rows: u32,
    on_data: DataSink,
    on_close: CloseSink,
) -> AppResult<Arc<SshConnection>> {
    let saved = !session.id.is_empty();
    // global settings injected by the UI
    let use_agent = session.opt_bool("ssh_agent");
    // jump hosts (gateway, or a chain of them): key file, or passwords (typed / keyring).
    // Asked before the target's password: in the order the connection needs them.
    let jumps = jump_chain(session, secrets_in, use_agent).await?;
    let hops = jumps.len();

    let credentials = match session.auth {
        AuthMethod::Password => match secrets_in.password.clone() {
            Some(p) => Credentials::Password(p),
            None => match (saved && session.remember_password).then(|| secrets::saved_password(&session.id)).flatten() {
                Some(p) => Credentials::Password(p),
                // no password yet: the keys of the SSH agents may be enough
                None if use_agent && crate::agent::has_keys().await => Credentials::Agent,
                None => return Err(AppError::NeedPassword),
            },
        },
        AuthMethod::Key => {
            if session.key_path.trim().is_empty() {
                return Err(AppError::Config(tr!("aucune clé privée sélectionnée", "no private key selected")));
            }
            let cert = session.opt("ssh_cert").trim();
            Credentials::Key {
                path: PathBuf::from(&session.key_path),
                passphrase: secrets_in.passphrase.clone(),
                cert: (!cert.is_empty()).then(|| PathBuf::from(cert)),
            }
        }
    };

    let x11_display = if session.opt_bool("x11") { Some(x11::local_display(session.opt("x11_display"))) } else { None };
    let params = ConnectParams {
        host: session.host.clone(),
        port: session.port,
        username: session.username.clone(),
        credentials,
        cols,
        rows,
        known_hosts: state.config_dir.join("known_hosts"),
        jumps,
        mode,
        x11_display,
        compression: session.opt_bool("compression"),
        // global setting injected by the UI ("0" disables it)
        keepalive: session.opt("keepalive").trim().parse().unwrap_or(30),
        agent: use_agent,
        agent_forward: session.opt_bool("agent_forward"),
        // global setting injected by the UI
        banner: session.opt_bool("banner").then_some(session.sftp_enabled),
        fetch: session.opt_bool("fetch"),
        auth_prompter: Some(make_auth_prompter(app.clone(), state.auth_waiters.clone())),
    };
    let prompter = make_prompter(app.clone(), state.hostkey_waiters.clone());
    let r = match SshConnection::connect(params, prompter, on_data, on_close).await {
        Ok(c) => {
            if saved
                && session.remember_password
                && secrets_in.remember
                && let Some(pw) = &secrets_in.password
                && let Err(e) = secrets::set_password(&session.id, pw)
            {
                log::warn!("keyring: {e}");
            }
            Ok(c)
        }
        // a stored password that no longer works must be asked again
        Err(AppError::AuthFailed) if secrets_in.password.is_none() && session.auth == AuthMethod::Password => {
            Err(AppError::NeedPassword)
        }
        Err(e) => Err(e),
    };
    jump_outcome(session, secrets_in, hops, r)
}

/// Opens a terminal tab for any session kind. Returns the connection id.
/// For RDP / VNC sessions with an SSH gateway (`jump_host`): connects to the gateway
/// and opens a local tunnel to the target. Returns the address to connect to.
async fn via_gateway(
    app: &AppHandle,
    state: &AppState,
    session: &Session,
    secrets_in: &SshSecrets,
) -> AppResult<(String, u16, Option<Arc<SshConnection>>)> {
    if session.opt("jump_host").trim().is_empty() {
        return Ok((session.host.clone(), session.port, None));
    }
    // the last jump host of the chain is the SSH server that opens the tunnel; the ones
    // before it are crossed to reach it
    let mut jumps = jump_chain(session, secrets_in, session.opt_bool("ssh_agent")).await?;
    let hops = jumps.len();
    let gw = jumps.pop().ok_or_else(|| AppError::Config("rebond SSH vide".into()))?;
    let last = hops - 1;
    let params = ConnectParams {
        host: gw.host,
        port: gw.port,
        username: gw.username,
        credentials: gw.credentials,
        cols: 80,
        rows: 24,
        known_hosts: state.config_dir.join("known_hosts"),
        jumps,
        mode: ShellMode::None,
        x11_display: None,
        compression: false,
        keepalive: session.opt("keepalive").trim().parse().unwrap_or(30),
        agent: session.opt_bool("ssh_agent"),
        agent_forward: false,
        banner: None,
        fetch: false,
        auth_prompter: Some(make_auth_prompter(app.clone(), state.auth_waiters.clone())),
    };
    let prompter = make_prompter(app.clone(), state.hostkey_waiters.clone());
    let r = SshConnection::connect(params, prompter, Arc::new(|_| {}), Arc::new(|_| {})).await.map_err(|e| match e {
        // the gateway is the last hop of the chain
        AppError::NeedPassword => AppError::need_hop_password(last),
        AppError::AuthFailed => AppError::hop_auth_failed(last),
        e => e,
    });
    let c = jump_outcome(session, secrets_in, hops, r)?;
    let tunnel = Forward {
        kind: ForwardKind::Local,
        bind_host: "127.0.0.1".into(),
        bind_port: 0,
        dest_host: session.host.clone(),
        dest_port: session.port,
    };
    match c.start_forward(&tunnel).await {
        Ok(port) => Ok(("127.0.0.1".into(), port, Some(c))),
        Err(e) => {
            c.disconnect().await;
            Err(e)
        }
    }
}

/// Password of a non-SSH session (FTP): typed, or from the keyring.
pub(super) fn rd_gateway_account(session_id: &str) -> String {
    format!("{session_id}#rdgw")
}

/// Remote Desktop Gateway of an RDP session (extra rdp_gateway = host[:port]). Without a
/// gateway account of its own, the session's account and password are used.
fn rd_gateway(
    session: &Session,
    user: &str,
    domain: &str,
    password: &str,
    args: &OpenArgs,
) -> AppResult<Option<rdp_client::RdGateway>> {
    let endpoint = session.opt("rdp_gateway").trim().to_string();
    if endpoint.is_empty() {
        return Ok(None);
    }
    if !session.opt("jump_host").trim().is_empty() {
        return Err(AppError::Config(tr!("RDP : choisis soit un rebond SSH, soit une passerelle RD, pas les deux", "RDP: choose either an SSH jump host or an RD gateway, not both")));
    }
    let own = session.opt("rdp_gateway_user").trim();
    let (username, password) = if own.is_empty() {
        (if domain.is_empty() { user.to_string() } else { format!("{domain}\\{user}") }, password.to_string())
    } else {
        let pw = match &args.jump_password {
            Some(p) => p.clone(),
            None if !session.id.is_empty() && session.remember_password => {
                secrets::saved_password(&rd_gateway_account(&session.id)).ok_or(AppError::NeedJumpPassword)?
            }
            None => return Err(AppError::NeedJumpPassword),
        };
        (own.to_string(), pw)
    };
    Ok(Some(rdp_client::RdGateway { endpoint, username, password, insecure: session.opt_bool("rdp_gateway_insecure") }))
}

fn session_password(session: &Session, typed: &Option<String>) -> AppResult<String> {
    match typed {
        Some(p) => Ok(p.clone()),
        None if !session.id.is_empty() && session.remember_password => {
            secrets::saved_password(&session.id).ok_or(AppError::NeedPassword)
        }
        None => Err(AppError::NeedPassword),
    }
}

#[tauri::command]
pub async fn term_open(app: AppHandle, state: State<'_, AppState>, args: OpenArgs) -> AppResult<String> {
    // a saved session is authoritative (the UI may hold a stale copy)
    let mut session = if args.session.id.is_empty() {
        args.session.clone()
    } else {
        state.store.lock().await.session(&args.session.id).cloned().unwrap_or(args.session.clone())
    };
    // global settings injected by the UI
    for k in ["keepalive", "ssh_agent", "agent_forward", "banner", "fetch"] {
        if let Some(v) = args.session.extra.get(k) {
            session.extra.insert(k.into(), v.clone());
        }
    }
    let conn_id = crate::config::new_id("c");
    // session log (global setting injected by the UI): terminals only
    let log = match args.session.extra.get("log_dir") {
        Some(dir) if !matches!(session.kind.as_str(), "rdp" | "vnc" | "ftp" | "sftp" | "browser") => {
            let dir = if dir.trim().is_empty() { crate::termlog::default_dir() } else { PathBuf::from(dir.trim()) };
            let name = if session.name.trim().is_empty() { session.host.clone() } else { session.name.clone() };
            match crate::termlog::TermLog::create(&dir, &name) {
                Ok(l) => Some(Arc::new(l)),
                Err(e) => {
                    log::warn!("journal de session impossible dans {} : {e}", dir.display());
                    None
                }
            }
        }
        _ => None,
    };
    if let (Some(l), Ok(mut logs)) = (&log, state.logs.lock()) {
        logs.insert(conn_id.clone(), l.clone());
    }
    let (on_data, on_close) = sinks(&app, &conn_id, log);

    let conn = match session.kind.as_str() {
        "ssh" => {
            let mode = match session.opt("command").trim() {
                "" => ShellMode::Shell,
                cmd => ShellMode::Command(cmd.to_string()),
            };
            let creds = args.ssh_secrets();
            let c = open_ssh(&app, &state, &session, &creds, mode, args.cols, args.rows, on_data.clone(), on_close).await?;
            // session tunnels: a failing one is reported in the terminal, not fatal
            for f in &session.forwards {
                match c.start_forward(f).await {
                    Ok(port) => on_data(format!("\x1b[90m[tunnel {}]\x1b[0m\r\n", forward_label(f, port)).into_bytes()),
                    Err(e) => on_data(format!("\x1b[33m[tunnel {} : {e}]\x1b[0m\r\n", forward_label(f, f.bind_port)).into_bytes()),
                }
            }
            Conn::Ssh(c)
        }
        "sftp" => {
            // file browser only: SSH connection without a shell
            let creds = args.ssh_secrets();
            Conn::Ssh(open_ssh(&app, &state, &session, &creds, ShellMode::None, 80, 24, on_data, on_close).await?)
        }
        "ftp" => {
            let anonymous = session.username.trim().is_empty() || session.username.eq_ignore_ascii_case("anonymous");
            let password = if anonymous { String::new() } else { session_password(&session, &args.password)? };
            let params = FtpParams {
                host: session.host.clone(),
                port: session.port,
                username: session.username.trim().to_string(),
                password: password.clone(),
                tls: if session.opt("ftp_tls") == "explicit" { FtpTls::Explicit } else { FtpTls::None },
                insecure: session.opt_bool("ftp_insecure"),
            };
            let c = match FtpConnection::connect(params).await {
                Err(AppError::AuthFailed) if args.password.is_none() && !anonymous => return Err(AppError::NeedPassword),
                r => r?,
            };
            if !anonymous && args.remember && session.remember_password && !session.id.is_empty() && args.password.is_some() {
                let _ = secrets::set_password(&session.id, &password);
            }
            Conn::Ftp(Arc::new(c))
        }
        "rdp" => {
            let creds = SshSecrets { password: None, passphrase: None, ..args.ssh_secrets() };
            let (host, port, gateway) = via_gateway(&app, &state, &session, &creds).await?;
            let opts = RdpOptions::from_session(&session);
            let external = session.opt("rdp_client") == "mstsc";
            let conn = if !external {
                // embedded client (default): drawn in the tab, password via the keyring / prompt
                let password = session_password(&session, &args.password)?;
                let (mut user, mut domain) = (session.username.trim().to_string(), opts.domain.clone());
                // "DOMAIN\user" (user@domain.tld is passed as is: CredSSP accepts UPNs)
                if let Some((d, u)) = user.clone().split_once('\\') {
                    (domain, user) = (d.to_string(), u.to_string());
                }
                let rd_gateway = rd_gateway(&session, &user, &domain, &password, &args)?;
                let gw_secret = rd_gateway.as_ref().filter(|_| args.jump_password.is_some()).map(|g| g.password.clone());
                let params = RdpParams {
                    host: host.clone(),
                    port,
                    cert_host: session.host.clone(),
                    cert_port: session.port,
                    username: user,
                    password: password.clone(),
                    domain: if domain.is_empty() { None } else { Some(domain) },
                    width: opts.width.min(8192) as u16,
                    height: opts.height.min(8192) as u16,
                    known_hosts: state.config_dir.join("rdp_known_hosts"),
                    clipboard: opts.clipboard,
                    share_dir: opts.drives.then(|| rdp_share_dir(&session)),
                    sound: opts.sound == "local",
                    monitors: if opts.size == "multimon" { local_monitors(&app) } else { Vec::new() },
                    gateway: rd_gateway,
                    quality: rdp_client::Quality::parse(session.opt("rdp_quality")),
                    scale: if session.opt("rdp_scale") == "100" { 100 } else { args.scale.unwrap_or(100) },
                    bitmap_cache: (session.opt("rdp_cache") != "0")
                        .then(crate::config::cache_dir)
                        .and_then(Result::ok)
                        .map(|d| crate::rdp_cache::cache_file(&d.join("rdp"), &session.host, session.port, &session.username)),
                    // straight to the server only: UDP cannot follow an SSH or RD gateway
                    udp: session.opt("rdp_udp") != "0" && host == session.host && port == session.port,
                };
                let prompter = make_prompter(app.clone(), state.hostkey_waiters.clone());
                match rdp_client::connect(params, prompter, on_close).await {
                    Ok(s) => {
                        if args.remember && session.remember_password && !session.id.is_empty() && args.password.is_some() {
                            let _ = secrets::set_password(&session.id, &password);
                        }
                        if let Some(p) = gw_secret.filter(|_| args.remember && session.remember_password && !session.id.is_empty()) {
                            let _ = secrets::set_password(&rd_gateway_account(&session.id), &p);
                        }
                        // system information: SSH to the same host with the same account (on demand)
                        let slot = if session.opt("rdp_monitor") == "0" {
                            MonitorSlot::Unavailable(tr!("informations système désactivées pour cette session", "system information disabled for this session"))
                        } else if gateway.is_some() {
                            MonitorSlot::Unavailable(tr!("session via un rebond SSH : informations système indisponibles", "session through an SSH jump host: system information unavailable"))
                        } else {
                            let u = session.username.trim();
                            let u = u.rsplit_once('\\').map(|(_, u)| u).unwrap_or(u);
                            MonitorSlot::Pending { host: session.host.clone(), username: u.to_string(), password: password.clone() }
                        };
                        state.monitors.lock().await.insert(conn_id.clone(), slot);
                        Conn::Rdp(Arc::new(s))
                    }
                    Err(e) => {
                        if let Some(g) = gateway {
                            g.disconnect().await;
                        }
                        // a stored password that no longer works must be asked again
                        return Err(match e {
                            AppError::AuthFailed if args.password.is_none() => AppError::NeedPassword,
                            // gateway refused the session's own account: ask the password again
                            AppError::JumpAuthFailed if session.opt("rdp_gateway_user").trim().is_empty() => {
                                if args.password.is_none() { AppError::NeedPassword } else { AppError::AuthFailed }
                            }
                            AppError::JumpAuthFailed if args.jump_password.is_none() => AppError::NeedJumpPassword,
                            e => e,
                        });
                    }
                }
            } else if cfg!(windows) {
                let content = rdp::rdp_file(&host, port, &session.username, &opts);
                let name = format!("orbiterm-{conn_id}");
                match ExternalProcess::launch_mstsc(&state.config_dir.join("rdp"), &name, &content, on_close) {
                    Ok(p) => Conn::External(p),
                    Err(e) => {
                        if let Some(g) = gateway {
                            g.disconnect().await;
                        }
                        return Err(e);
                    }
                }
            } else {
                let spec = PtySpawn {
                    program: rdp::freerdp()?.to_string_lossy().into_owned(),
                    args: rdp::freerdp_args(&host, port, &session.username, &opts),
                    cwd: None,
                    env: vec![],
                    cols: clamp16(args.cols),
                    rows: clamp16(args.rows),
                };
                let c = tokio::task::spawn_blocking(move || PtyConnection::spawn(spec, on_data, on_close))
                    .await
                    .map_err(|e| AppError::Conn(e.to_string()))??;
                Conn::Pty(c)
            };
            if let Some(g) = gateway {
                state.gateways.lock().await.insert(conn_id.clone(), g);
            }
            conn
        }
        "vnc" => {
            let creds = SshSecrets { password: None, passphrase: None, ..args.ssh_secrets() };
            let (host, port, gateway) = via_gateway(&app, &state, &session, &creds).await?;
            let bridge = match VncBridge::start(host, port, on_close).await {
                Ok(b) => b,
                Err(e) => {
                    if let Some(g) = gateway {
                        g.disconnect().await;
                    }
                    return Err(e);
                }
            };
            if let Some(g) = gateway {
                state.gateways.lock().await.insert(conn_id.clone(), g);
            }
            Conn::Vnc(Arc::new(bridge))
        }
        "telnet" | "rlogin" => {
            let mode = if session.kind == "telnet" { Mode::Telnet } else { Mode::Rlogin };
            let c = TcpTermConnection::connect(
                mode,
                &session.host,
                session.port,
                &session.username,
                clamp16(args.cols),
                clamp16(args.rows),
                on_data,
                on_close,
            )
            .await?;
            Conn::Tcp(c)
        }
        "serial" => {
            let s = session.clone();
            let c = tokio::task::spawn_blocking(move || SerialConnection::open(&s, on_data, on_close))
                .await
                .map_err(|e| AppError::Conn(e.to_string()))??;
            Conn::Serial(c)
        }
        _ => {
            let spec = pty_spec(&session, args.cols, args.rows)?;
            // system summary (global setting injected by the UI) before the shell's own output
            if session.opt_bool("fetch") {
                let s = session.clone();
                let cols = args.cols;
                let job = tokio::task::spawn_blocking(move || local_summary(&s, cols));
                // WSL may have to start first
                let wait = if session.kind == "wsl" || session.opt("shell").starts_with("wsl:") { 15 } else { 6 };
                if let Ok(Ok(Some(text))) = tokio::time::timeout(std::time::Duration::from_secs(wait), job).await {
                    on_data(text.into_bytes());
                }
            }
            let c = tokio::task::spawn_blocking(move || PtyConnection::spawn(spec, on_data, on_close))
                .await
                .map_err(|e| AppError::Conn(e.to_string()))??;
            Conn::Pty(c)
        }
    };
    state.conns.lock().await.insert(conn_id.clone(), conn);
    Ok(conn_id)
}

#[tauri::command]
pub async fn hostkey_answer(state: State<'_, AppState>, request_id: String, accept: bool) -> AppResult<()> {
    if let Some(tx) = state.hostkey_waiters.lock().await.remove(&request_id) {
        let _ = tx.send(accept);
    }
    Ok(())
}

/// Answers of the user to a two-factor question (None: cancelled).
#[tauri::command]
pub async fn auth_answer(state: State<'_, AppState>, request_id: String, answers: Option<Vec<String>>) -> AppResult<()> {
    if let Some(tx) = state.auth_waiters.lock().await.remove(&request_id) {
        let _ = tx.send(answers);
    }
    Ok(())
}

#[tauri::command]
pub async fn term_write(state: State<'_, AppState>, conn_id: String, data: String) -> AppResult<()> {
    state.conn(&conn_id).await?.write(data.as_bytes()).await
}

/// Raw bytes typed / sent to a terminal (base64): ZMODEM transfers.
#[tauri::command]
pub async fn term_write_bytes(state: State<'_, AppState>, conn_id: String, data: String) -> AppResult<()> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|e| AppError::Conn(tr!("données invalides : {e}", "invalid data: {e}")))?;
    state.conn(&conn_id).await?.write(&bytes).await
}

/// Lines completed in a terminal tab, appended to its session log (if any).
#[tauri::command]
pub fn term_log(state: State<'_, AppState>, conn_id: String, text: String) {
    let log = state.logs.lock().ok().and_then(|l| l.get(&conn_id).cloned());
    if let Some(l) = log {
        l.write_text(&text);
    }
}

#[tauri::command]
pub async fn term_resize(state: State<'_, AppState>, conn_id: String, cols: u32, rows: u32) -> AppResult<()> {
    state.conn(&conn_id).await?.resize(cols, rows).await
}

#[tauri::command]
pub async fn term_close(app: AppHandle, state: State<'_, AppState>, conn_id: String) -> AppResult<()> {
    let log = state.logs.lock().ok().and_then(|l| l.get(&conn_id).cloned());
    if let Some(l) = log {
        // the tab may still send its last lines: closed a moment later
        let id = conn_id.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            l.close("onglet fermé");
            if let Ok(mut logs) = app.state::<AppState>().logs.lock() {
                logs.remove(&id);
            }
        });
    }
    let conn = state.conns.lock().await.remove(&conn_id);
    if let Some(c) = conn {
        c.close().await;
    }
    let gateway = state.gateways.lock().await.remove(&conn_id);
    if let Some(g) = gateway {
        g.disconnect().await;
    }
    let monitor = state.monitors.lock().await.remove(&conn_id);
    if let Some(MonitorSlot::Ready(m)) = monitor {
        m.disconnect().await;
    }
    Ok(())
}

/// System information of the remote host of a tab (SSH session, or RDP session
/// whose host also accepts SSH with the same account).
/// Local folder shared with the remote computer (embedded RDP): the chosen one, else the home folder.
fn rdp_share_dir(session: &Session) -> std::path::PathBuf {
    let d = session.opt("rdp_share_dir").trim();
    if !d.is_empty() {
        return std::path::PathBuf::from(d);
    }
    directories::UserDirs::new().map(|u| u.home_dir().to_path_buf()).unwrap_or_else(|| std::path::PathBuf::from("."))
}

/// Monitors of this computer (physical pixels), for a multi-monitor RDP session.
fn local_monitors(app: &AppHandle) -> Vec<(i32, i32, u32, u32, bool)> {
    let primary = app.primary_monitor().ok().flatten().map(|m| *m.position());
    app.available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let (p, s) = (m.position(), m.size());
            (p.x, p.y, s.width, s.height, Some(*p) == primary)
        })
        .collect()
}

