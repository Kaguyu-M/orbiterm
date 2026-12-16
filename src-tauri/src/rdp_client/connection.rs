//! Connection: transport, negotiation, CredSSP, redirections, until the session is active.

use super::*;

/// Keyboard layout announced to the server (the remote session uses it).
fn keyboard_layout() -> u32 {
    #[cfg(windows)]
    {
        // HKCU\Keyboard Layout\Preload\1 = "0000040c" (French) …
        if let Ok(k) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey("Keyboard Layout\\Preload")
            && let Ok(v) = k.get_value::<String, _>("1")
            && let Ok(n) = u32::from_str_radix(v.trim(), 16)
        {
            return n & 0xffff;
        }
    }
    #[cfg(not(windows))]
    {
        let lang = std::env::var("LANG").unwrap_or_default();
        let l = match lang.get(..5).unwrap_or("") {
            "fr_FR" => 0x040c,
            "fr_BE" => 0x080c,
            "fr_CH" => 0x100c,
            "fr_CA" => 0x0c0c,
            "de_DE" => 0x0407,
            "en_GB" => 0x0809,
            "es_ES" => 0x040a,
            "it_IT" => 0x0410,
            _ => 0,
        };
        if l != 0 {
            return l;
        }
    }
    0x0409
}

fn client_name() -> String {
    let n = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "orbiterm".into());
    n.chars().take(15).collect()
}

/// Graphics pipeline (RDPGFX), as used by the Windows client: the server encodes the desktop
/// in H.264 (or RemoteFX progressive), far less data and server work than bitmap updates.
/// Windows only for now (H.264 decoded by Media Foundation); ORBITERM_RDP_NOGFX=1 turns it off.
pub(super) fn gfx_enabled() -> bool {
    (cfg!(windows) || cfg!(target_os = "linux")) && std::env::var_os("ORBITERM_RDP_NOGFX").is_none()
}

#[cfg(windows)]
fn h264_decoder() -> Option<Box<dyn ironrdp_egfx::decode::H264Decoder>> {
    use ironrdp_egfx::decode::YuvMatrix;
    match ironrdp_egfx_native::MediaFoundationH264Decoder::new(YuvMatrix::Bt709Full) {
        Ok(d) => Some(Box::new(d)),
        Err(e) => {
            // Windows N editions without the Media Feature Pack: RemoteFX progressive instead
            log::warn!("RDP : décodeur H.264 de Windows indisponible ({e})");
            None
        }
    }
}

/// Linux: the system's GStreamer (graphics card through VA-API, else gst-libav / openh264).
#[cfg(target_os = "linux")]
fn h264_decoder() -> Option<Box<dyn ironrdp_egfx::decode::H264Decoder>> {
    crate::gst_h264::GstH264::new().map(|d| Box::new(d) as Box<dyn ironrdp_egfx::decode::H264Decoder>)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn h264_decoder() -> Option<Box<dyn ironrdp_egfx::decode::H264Decoder>> {
    None
}

/// Client of the graphics pipeline channel. IronRDP composes the pipeline's picture into the
/// session image after each PDU, unless the tab composites it (the handler then records the
/// commands for the tab, see [crate::rdp_gpu]).
fn graphics_client(queue: &crate::rdp_gpu::GpuQueue, cache: Option<&PathBuf>) -> GraphicsPipelineClient {
    let mut gfx = GraphicsPipelineClient::new(Box::new(crate::rdp_gpu::GfxEvents(queue.clone())), h264_decoder());
    // frames are acknowledged once the tab has shown them (see `active_session`)
    gfx.set_deferred_frame_ack(true);
    // WebKitGTK cannot decode H.264 (WebCodecs aborts its web process): GStreamer decodes
    // it here and the tab gets the YUV planes
    #[cfg(not(windows))]
    gfx.set_tab_decodes_avc(false);
    if let Some(path) = cache {
        gfx = gfx.with_persistent_cache(Box::new(crate::rdp_cache::FileCache::new(path.clone())));
    }
    gfx
}

/// Picture coding in use, shown in the statistics: 0 bitmap updates, 1 graphics pipeline,
/// 2 graphics pipeline with H.264.
pub(super) fn picture_mode(stage: &ironrdp_session::ActiveStage) -> u8 {
    match stage.get_dvc::<GraphicsPipelineClient>() {
        Some(c) if c.processor().is_active() => {
            if c.processor().codec_capabilities().avc420 { 2 } else { 1 }
        }
        _ => 0,
    }
}

/// Desktop scale factor sent to the server (MS-RDPBCGR: 100 to 500 %), None at 100 %.
pub fn scale_factor(scale: u32) -> Option<u32> {
    (scale > 100).then(|| scale.min(500))
}

/// Device scale factor matching a desktop scale (the protocol only knows 100, 140 and 180 %).
fn device_scale(scale: u32) -> u32 {
    match scale {
        0..=132 => 100,
        133..=165 => 140,
        _ => 180,
    }
}

/// Physical size in millimetres of a desktop of `w` × `h` pixels shown at `scale` %
/// (96 dpi at 100 %): the server derives its DPI from it.
pub(super) fn physical_mm(w: u16, h: u16, scale: u32) -> (u32, u32) {
    let mm = |px: u16| ((f64::from(px) * 25.4 * 100.0 / (96.0 * f64::from(scale.max(100)))).round() as u32).clamp(10, 10000);
    (mm(w), mm(h))
}

fn desktop_w(p: &RdpParams) -> u16 {
    monitor_layout(&p.monitors).map_or(p.width, |(w, _, _)| w)
}

fn desktop_h(p: &RdpParams) -> u16 {
    monitor_layout(&p.monitors).map_or(p.height, |(_, h, _)| h)
}

pub(super) fn connector_config(p: &RdpParams, slow: bool) -> AppResult<ironrdp_connector::Config> {
    let codecs = client_codecs_capabilities(&[]).map_err(|e| AppError::Conn(tr!("codecs RDP : {e}", "RDP codecs: {e}")))?;
    use ironrdp_pdu::gcc::ConnectionType;
    // slow link: the same choices as mstsc's "low-speed broadband" experience
    let (connection_type, color_depth, performance_flags) = if slow {
        (
            ConnectionType::BroadbandLow,
            // 16-bit colours only without the graphics pipeline: xrdp drops the pipeline
            // (RemoteFX, H.264) for a 16-bit client and falls back to bitmap updates, twice as
            // slow; the pipeline's codecs are 32-bit and compress far better anyway
            if gfx_enabled() { 32 } else { 16 },
            PerformanceFlags::DISABLE_WALLPAPER
                | PerformanceFlags::DISABLE_FULLWINDOWDRAG
                | PerformanceFlags::DISABLE_MENUANIMATIONS
                | PerformanceFlags::DISABLE_CURSOR_SHADOW,
        )
    } else {
        // local network: mstsc's "LAN" experience (window contents shown while dragged,
        // font smoothing, desktop composition); IronRDP's default only drew window outlines
        (ConnectionType::Lan, 32, PerformanceFlags::ENABLE_FONT_SMOOTHING | PerformanceFlags::ENABLE_DESKTOP_COMPOSITION)
    };
    // automatic quality: the server measures the link (round trip, bandwidth) at connection time
    // and during the session, and adapts what it sends (H.264 quality…) — like mstsc's
    // "detect connection quality automatically"
    let connection_type = if p.quality == Quality::Auto { ConnectionType::Autodetect } else { connection_type };
    Ok(ironrdp_connector::Config {
        credentials: Credentials::UsernamePassword { username: p.username.clone(), password: p.password.clone() },
        domain: p.domain.clone(),
        enable_tls: true,
        enable_credssp: true,
        keyboard_type: ironrdp_pdu::gcc::KeyboardType::IBM_ENHANCED,
        keyboard_subtype: 0,
        keyboard_layout: keyboard_layout(),
        keyboard_functional_keys_count: 12,
        ime_file_name: String::new(),
        dig_product_id: String::new(),
        desktop_size: match monitor_layout(&p.monitors) {
            Some((w, h, _)) => DesktopSize { width: w, height: h },
            None => DesktopSize { width: p.width, height: p.height },
        },
        desktop_scale_factor: scale_factor(p.scale).unwrap_or(0),
        monitor_layout: monitor_layout(&p.monitors)
            .filter(|(_, _, m)| m.len() > 1)
            .map(|(_, _, monitors)| ironrdp_pdu::gcc::ClientMonitorData { monitors }),
        desktop_physical_size: scale_factor(p.scale).map(|s| physical_mm(desktop_w(p), desktop_h(p), s)),
        desktop_orientation: None,
        device_scale_factor: scale_factor(p.scale).map(device_scale),
        monitor_extended_layout: None,
        relative_mouse_input: false,
        enable_standard_rdp_security: false,
        connection_type,
        remote_application_mode: false,
        rail_support_level: ironrdp_pdu::rdp::capability_sets::RailSupportLevel::empty(),
        support_dyn_vc_gfx_protocol: gfx_enabled(),
        enable_audio_capture: false,
        bitmap: Some(BitmapConfig { color_depth, lossy_compression: true, codecs }),
        client_build: 0,
        client_name: client_name(),
        client_dir: String::new(),
        platform: if cfg!(windows) { MajorPlatformType::WINDOWS } else { MajorPlatformType::UNIX },
        hardware_id: None,
        license_cache: None,
        enable_server_pointer: true,
        // without NLA (TLS only), log on with the same credentials instead of the logon screen
        autologon: !p.password.is_empty(),
        enable_audio_playback: p.sound,
        request_data: None,
        pointer_software_rendering: false,
        // reliable UDP (MS-RDPEUDP + TLS), the channels moved onto it by Soft-Sync, as mstsc
        // does (the lossy transport is not implemented; Windows forces it to TCP by default anyway)
        multitransport_flags: p.udp.then_some(
            ironrdp_pdu::gcc::MultiTransportFlags::TRANSPORT_TYPE_UDP_FECR
                | ironrdp_pdu::gcc::MultiTransportFlags::TRANSPORT_TYPE_UDP_PREFERRED
                | ironrdp_pdu::gcc::MultiTransportFlags::SOFT_SYNC_TCP_TO_UDP,
        ),
        // no bulk compression: xrdp then compresses even the share-data PDUs of the
        // Deactivation-Reactivation sequence, which IronRDP cannot decode there (the
        // session dropped right after the logon on Kali / xrdp)
        compression_type: None,
        performance_flags,
        timezone_info: TimezoneInfo::default(),
        alternate_shell: String::new(),
        work_dir: String::new(),
    })
}

/// No Kerberos KDC proxy: CredSSP uses NTLM.
struct NoNetwork;

impl ironrdp_tokio::NetworkClient for NoNetwork {
    async fn send(
        &mut self,
        _req: &ironrdp_connector::sspi::generator::NetworkRequest,
    ) -> ironrdp_connector::ConnectorResult<Vec<u8>> {
        Err(ironrdp_connector::general_err!("Kerberos non pris en charge"))
    }
}

fn map_connect_err(e: ironrdp_connector::ConnectorError) -> AppError {
    let msg = format!("{e:#}");
    match e.kind() {
        ConnectorErrorKind::AccessDenied => AppError::AuthFailed,
        ConnectorErrorKind::Credssp(se) => {
            // the server refused the credentials: it answers with an NTSTATUS
            match se.nstatus.map(|n| n.0) {
                Some(0xC000_0234) => AppError::Conn(tr!("RDP : compte verrouillé", "RDP: account locked")),
                Some(0xC000_0072) => AppError::Conn(tr!("RDP : compte désactivé", "RDP: account disabled")),
                Some(0xC000_0071 | 0xC000_0193) => AppError::Conn(tr!("RDP : mot de passe ou compte expiré", "RDP: password or account expired")),
                Some(0xC000_0224) => AppError::Conn(tr!("RDP : le mot de passe doit être changé avant la connexion", "RDP: the password must be changed before signing in")),
                Some(0xC000_006F | 0xC000_0070) => AppError::Conn(tr!("RDP : connexion non autorisée à cette heure / depuis ce poste", "RDP: sign-in not allowed at this time / from this computer")),
                Some(_) => AppError::AuthFailed,
                None if matches!(se.error_type, sspi_kind::LogonDenied | sspi_kind::NoCredentials) => AppError::AuthFailed,
                None => AppError::Conn(tr!("RDP (NLA) : {} ({:?})", "RDP (NLA): {} ({:?})", se.description, se.error_type)),
            }
        }
        _ => AppError::Conn(tr!("RDP : {}", "RDP: {}", readable(&msg))),
    }
}

/// IronRDP error text without its source locations ("[write all @ …/framed.rs:314] custom
/// error"); an I/O failure without detail means the link dropped during the exchange.
pub(super) fn readable(msg: &str) -> String {
    let mut out = String::new();
    let mut rest = msg;
    while let Some(start) = rest.find('[') {
        let Some(end) = rest[start..].find(']') else { break };
        if !rest[start..start + end].contains(" @ ") {
            out.push_str(&rest[..start + end + 1]);
            rest = &rest[start + end + 1..];
        } else {
            out.push_str(&rest[..start]);
            rest = rest[start + end + 1..].trim_start();
        }
    }
    out.push_str(rest);
    let out = out.trim().to_string();
    if out.is_empty() || out == "custom error" {
        tr!("la connexion a été coupée pendant l'ouverture de la session", "the connection was cut while the session was opening")
    } else {
        out
    }
}

use ironrdp_connector::sspi::ErrorKind as sspi_kind;
pub(super) trait AsyncReadWrite: AsyncRead + AsyncWrite {}
impl<T> AsyncReadWrite for T where T: AsyncRead + AsyncWrite {}
pub(super) type Framed = ironrdp_tokio::TokioFramed<Box<dyn AsyncReadWrite + Unpin + Send + Sync>>;

/// Connects and logs on, then runs the session and its viewer bridge.
///
/// IronRDP's futures are not `Send`: everything runs on a dedicated thread with its own
/// single-threaded runtime; the outcome of the logon comes back through a oneshot.
pub async fn connect(p: RdpParams, prompter: HostKeyPrompter, on_close: CloseSink) -> AppResult<RdpSession> {
    crate::tls_provider();
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel::<AppResult<(u16, String, (u16, u16))>>();
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let loop_tx = cmd_tx.clone();
    std::thread::Builder::new()
        .name("rdp-session".into())
        .spawn(move || {
            multimedia_thread();
            let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(rt) => rt,
                Err(e) => {
                    let _ = ready_tx.send(Err(AppError::Conn(e.to_string())));
                    return;
                }
            };
            rt.block_on(async move {
                let scale = p.scale;
                let (framed, result, channels) = match establish_following(&p, &prompter, None).await {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                let listener = match TcpListener::bind("127.0.0.1:0").await {
                    Ok(l) => l,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e.into()));
                        return;
                    }
                };
                let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
                let token = uuid::Uuid::new_v4().simple().to_string();
                let desktop = (result.desktop_size.width, result.desktop_size.height);
                tokio::spawn(accept_viewers(listener, format!("/{token}"), loop_tx.clone()));
                if ready_tx.send(Ok((port, token, desktop))).is_err() {
                    return;
                }
                let mut cmd_rx = cmd_rx;
                let mut session = Some((framed, result, channels));
                let mut viewer = None;
                let mut hops = 0;
                let reason = loop {
                    let Some((framed, result, channels)) = session.take() else { break String::new() };
                    let mut redirected = None;
                    let r = active_session(framed, result, channels, loop_tx.clone(), &mut cmd_rx, scale, viewer.take(), &mut redirected).await;
                    match (r, redirected) {
                        (Ok(_), Some((pdu, v))) => {
                            hops += 1;
                            if hops > MAX_REDIRECTIONS {
                                break crate::ssh::lost(tr!("le serveur RDP redirige la connexion en boucle", "the RDP server keeps redirecting the connection"));
                            }
                            viewer = v;
                            match establish_following(&p, &prompter, Some(pdu)).await {
                                Ok(c) => session = Some(c),
                                Err(e) => {
                                    log::warn!("RDP : redirection impossible : {e}");
                                    break crate::ssh::lost(tr!("redirection RDP impossible : {e}", "RDP redirection failed: {e}"));
                                }
                            }
                        }
                        (Ok(r), _) => break r,
                        (Err(e), _) => {
                            log::warn!("RDP : connexion interrompue : {e}");
                            log::debug!("RDP : détail de l'erreur : {e:?}");
                            break crate::ssh::lost(tr!("connexion RDP interrompue : {e}", "RDP connection interrupted: {e}"));
                        }
                    }
                };
                on_close(reason);
            });
        })
        .map_err(|e| AppError::Conn(e.to_string()))?;
    let (port, token, desktop) = ready_rx.await.map_err(|_| AppError::Conn(tr!("session RDP interrompue", "RDP session interrupted")))??;
    Ok(RdpSession { port, token, cmd: cmd_tx, desktop })
}

/// Windows: the session thread (network, decoding, frames for the tab) gets the "Games"
/// multimedia class, as the Windows client does for its own threads (AvSetMmThreadCharacteristics):
/// the scheduler keeps it running while other programs load the processor.
fn multimedia_thread() {
    #[cfg(windows)]
    {
        let task: Vec<u16> = "Games\0".encode_utf16().collect();
        let mut index = 0u32;
        // SAFETY: NUL-terminated string and a valid out pointer; the registration ends with the thread.
        let h = unsafe { windows_sys::Win32::System::Threading::AvSetMmThreadCharacteristicsW(task.as_ptr(), &mut index) };
        if h.is_null() {
            log::debug!("RDP : classe multimédia du thread refusée");
        }
    }
}

pub(super) struct Channels {
    pub(super) clip: Option<mpsc::UnboundedReceiver<ClipEvent>>,
    /// commands of the graphics pipeline for a tab that composites it (see [crate::rdp_gpu])
    pub(super) gpu: Option<crate::rdp_gpu::GpuQueue>,
    /// sound frames for the tab
    pub(super) audio: Option<mpsc::UnboundedReceiver<Vec<u8>>>,
    pub(super) drive: bool,
    /// RDPDR PDUs received on the dynamic channel (Windows over UDP)
    pub(super) rdpdr: Option<mpsc::UnboundedReceiver<Vec<u8>>>,
    /// UDP transport the dynamic channels may move onto (see crate::rdp_udp)
    pub(super) udp: Option<ironrdp_rdpeudp_tokio::UdpTransport>,
    /// `host:port`, the key of the UDP failures (see [crate::rdp_udp::failed])
    pub(super) server: String,
}

/// How the connection sequence ended.
enum Established {
    Connected(Box<(Framed, ironrdp_connector::ConnectionResult, Channels)>),
    /// the server sent the client elsewhere before the session started
    Redirected(Box<ServerRedirectionPdu>),
}

/// The Server Redirection PDU asks for RDSTLS: its password cookie is encrypted for the target.
fn wants_rdstls(r: &ServerRedirectionPdu) -> bool {
    r.flags.contains(ServerRedirectionFlags::PASSWORD_IS_PK_ENCRYPTED) && r.redirection_guid.is_some() && r.password.is_some()
}

/// Load-balancing information of a redirection, as the X.224 routing token (the encoder adds
/// the CR LF the server may already have put).
fn routing_token(lb: &[u8]) -> Option<String> {
    let lb = lb.strip_suffix(b"\r\n").unwrap_or(lb);
    let lb = lb.strip_suffix(b"\0").unwrap_or(lb);
    String::from_utf8(lb.to_vec()).ok().filter(|s| !s.is_empty())
}

async fn establish(
    mut p: RdpParams,
    prompter: HostKeyPrompter,
    redirect: Option<&ServerRedirectionPdu>,
) -> AppResult<Established> {
    // key of the UDP failures: the server asked for, whatever the redirections
    let server = format!("{}:{}", p.host, p.port);
    if p.udp && !crate::rdp_udp::allowed(&server) {
        log::info!("RDP : {server} reste en TCP (transport UDP interrompu il y a peu)");
        p.udp = false;
    }
    if let Some(r) = redirect {
        // GNOME Remote Desktop sends the client back to the same address (login screen, then the
        // user's session); a target address is only followed without an RD Gateway
        if let Some(addr) = r.target_net_address.as_deref().map(str::trim).filter(|a| !a.is_empty())
            && p.gateway.is_none()
            && addr != p.host
        {
            log::info!("RDP : redirection vers {addr}");
            p.host = addr.to_string();
        }
        if let Some(u) = r.username.as_deref().filter(|u| !u.is_empty()) {
            p.username = u.to_string();
        }
        if let Some(d) = r.domain.as_deref().filter(|d| !d.is_empty()) {
            p.domain = Some(d.to_string());
        }
    }
    if p.username.trim().is_empty() {
        return Err(AppError::Config(tr!("RDP : indique le nom d'utilisateur dans les paramètres de la session", "RDP: enter the user name in the session settings")));
    }
    let (stream, client_addr, rtt, peer) = open_transport(&p).await?;
    let slow = slow_link(p.quality, rtt);
    log::info!("RDP {}:{} : profil {}", p.host, p.port, if slow { "lien lent" } else { "réseau local" });
    let mut framed = ironrdp_tokio::TokioFramed::new(stream);
    let mut dvc = DrdynvcClient::new().with_dynamic_channel(DisplayControlClient::new(|_| Ok(Vec::new())));
    // shared clipboard: the static channel, and the dynamic one Windows uses over UDP
    let (mut clip_static, mut clip_rx) = (None, None);
    if p.clipboard {
        let (cliprdr, clip_dvc, rx) = rdp_channels::clipboard();
        dvc = dvc.with_dynamic_channel(clip_dvc);
        (clip_static, clip_rx) = (Some(cliprdr), Some(rx));
    }
    // sound: the static channel, and the dynamic one (GNOME Remote Desktop, Windows 8 and later)
    let mut audio_static = None;
    if p.sound {
        let (rdpsnd, rdpsnd_dvc, rx) = rdp_channels::audio();
        dvc = dvc.with_dynamic_channel(rdpsnd_dvc);
        audio_static = Some((rdpsnd, rx));
    }
    // device redirection (shared folder, and needed by Windows for the sound): the dynamic
    // channel Windows uses over UDP
    let mut rdpdr_rx = None;
    if p.sound || p.share_dir.is_some() {
        let (rdpdr_dvc, rx) = rdp_channels::rdpdr_dvc();
        dvc = dvc.with_dynamic_channel(rdpdr_dvc);
        rdpdr_rx = Some(rx);
    }
    let mut gpu_queue = None;
    if gfx_enabled() {
        let queue = crate::rdp_gpu::GpuQueue::default();
        gpu_queue = Some(queue.clone());
        let cache = p.bitmap_cache.clone();
        // a new client each time the server opens the channel: xrdp closes and reopens it on
        // every resize of the desktop (a client made once could not be opened again: black screen)
        dvc = dvc.with_dynamic_channel_factory(ironrdp_egfx::CHANNEL_NAME, move || graphics_client(&queue, cache.as_ref()));
    }
    use ironrdp_pdu::gcc::{ClientClusterData, RedirectionFlags, RedirectionVersion};
    let mut connector = ClientConnector::new(connector_config(&p, slow)?, client_addr)
        .with_static_channel(dvc)
        // the client follows Server Redirection PDUs (GNOME Remote Desktop's remote login only
        // hands the session over to clients that announce it, as mstsc does)
        .with_cluster_data(ClientClusterData {
            flags: if redirect.is_some() {
                RedirectionFlags::REDIRECTION_SUPPORTED | RedirectionFlags::REDIRECTED_SESSION_FIELD_VALID
            } else {
                RedirectionFlags::REDIRECTION_SUPPORTED
            },
            redirection_version: RedirectionVersion::V4,
            redirected_session_id: redirect.map_or(0, |r| r.session_id),
        });
    let rdstls = redirect.filter(|r| wants_rdstls(r));
    if let Some(r) = redirect {
        if let Some(token) = r.load_balance_info.as_deref().and_then(routing_token) {
            connector = connector.with_load_balance_info(token);
        }
        if let Some(cookie) = &r.password {
            connector = connector.with_redirection_password_cookie(cookie.clone());
        }
        if rdstls.is_some() {
            connector = connector.with_rdstls();
        }
    }
    let mut channels = Channels { clip: None, gpu: gpu_queue, drive: false, audio: None, rdpdr: rdpdr_rx, udp: None, server };
    if let Some(cliprdr) = clip_static {
        connector.attach_static_channel(cliprdr);
        channels.clip = clip_rx;
    }
    if let Some(dir) = &p.share_dir {
        let rdpdr = rdp_channels::drive_channel(dir)
            .map_err(|e| AppError::Config(tr!("RDP, dossier partagé : {e}", "RDP, shared folder: {e}")))?;
        connector.attach_static_channel(rdpdr);
        channels.drive = true;
    }
    if let Some((rdpsnd, rx)) = audio_static {
        if !channels.drive {
            // Windows redirects the sound only to clients that also have RDPDR
            connector.attach_static_channel(rdp_channels::empty_device_channel());
        }
        connector.attach_static_channel(rdpsnd);
        channels.audio = Some(rx);
    } else if channels.drive {
        // Windows only answers on RDPDR when RDPSND is advertised too (MS-RDPEFS appendix A<1>);
        // no audio format is offered, so nothing is played
        connector.attach_static_channel(ironrdp_rdpsnd::client::Rdpsnd::new(Box::new(
            ironrdp_rdpsnd::client::NoopRdpsndBackend,
        )));
    }

    let should_upgrade = tokio::time::timeout(NEGOTIATION_TIMEOUT, ironrdp_tokio::connect_begin(&mut framed, &mut connector))
        .await
        .map_err(|_| AppError::Conn(tr!("{}:{} : le serveur RDP ne répond pas à la négociation", "{}:{}: the RDP server does not answer the negotiation", p.host, p.port)))?
        .map_err(map_connect_err)?;
    let (initial, leftover) = framed.into_inner();
    let (mut tls, cert) = tokio::time::timeout(NEGOTIATION_TIMEOUT, ironrdp_tls::upgrade(initial, &p.host))
        .await
        .map_err(|_| AppError::Conn(tr!("{}:{} : le passage en TLS n'aboutit pas", "{}:{}: the switch to TLS fails", p.host, p.port)))?
        .map_err(|e| AppError::Conn(tr!("TLS : {e}", "TLS: {e}")))?;
    let public_key = ironrdp_tls::extract_tls_server_public_key(&cert)
        .ok_or_else(|| AppError::Conn(tr!("certificat du serveur illisible", "unreadable server certificate")))?
        .to_owned();

    // trust on first use, like SSH host keys
    let fp = fingerprint(&public_key);
    match cert_check(&p.known_hosts, &p.cert_host, p.cert_port, &fp) {
        HostKeyStatus::Known => {}
        status => {
            let q = HostKeyQuestion {
                host: p.cert_host.clone(),
                port: p.cert_port,
                algorithm: "Certificat RDP (TLS)".into(),
                fingerprint: fp.clone(),
                status,
            };
            if !prompter(q).await {
                return Err(AppError::HostKeyRejected);
            }
            cert_learn(&p.known_hosts, &p.cert_host, p.cert_port, &fp)?;
        }
    }

    // redirected connection: RDSTLS replaces CredSSP (the server checks the cookies it issued)
    if let Some(r) = rdstls {
        let creds = crate::rdstls::Credentials {
            redirection_guid: r.redirection_guid.as_deref().unwrap_or_default(),
            username: &p.username,
            domain: p.domain.as_deref().unwrap_or_default(),
            password: r.password.as_deref().unwrap_or_default(),
        };
        tokio::time::timeout(NEGOTIATION_TIMEOUT, crate::rdstls::authenticate(&mut tls, &creds))
            .await
            .map_err(|_| AppError::Conn(tr!("RDSTLS : le serveur ne répond pas", "RDSTLS: the server does not answer")))?
            .map_err(AppError::Conn)?;
        log::info!("RDP : reconnexion RDSTLS acceptée");
    }

    let upgraded = ironrdp_tokio::mark_as_upgraded(should_upgrade, &mut connector);
    let erased: Box<dyn AsyncReadWrite + Unpin + Send + Sync> = Box::new(tls);
    let mut framed: Framed = ironrdp_tokio::TokioFramed::new_with_leftover(erased, leftover);
    // UDP transport offered by the server (see crate::rdp_udp): opened to the address of the TCP
    // connection, the session stays on TCP when it cannot be
    let mut udp: Option<ironrdp_rdpeudp_tokio::UdpTransport> = None;
    let udp_peer = peer.filter(|_| p.udp);
    let host = p.host.clone();
    let result = tokio::time::timeout(
        Duration::from_secs(40),
        ironrdp_tokio::connect_finalize_with_multitransport(
            upgraded,
            connector,
            &mut framed,
            &mut NoNetwork,
            ServerName::new(p.host.clone()),
            public_key,
            None,
            async |request: ironrdp_pdu::rdp::multitransport::MultitransportRequestPdu, soft_sync: bool| {
                // one tunnel at a time (the second request, if any, is the lossy transport)
                let opened = match udp_peer {
                    Some(peer) if udp.is_none() => crate::rdp_udp::open(&request, soft_sync, peer, &host, &fp).await,
                    _ => None,
                };
                let ok = opened.is_some();
                if ok {
                    udp = opened;
                }
                Ok(crate::rdp_udp::result(ok))
            },
        ),
    )
    .await
    .map_err(|_| AppError::Conn(tr!("le serveur RDP ne termine pas la connexion", "the RDP server does not finish the connection")))?
    .map_err(map_connect_err)?;
    let result = match result {
        ironrdp_connector::ConnectionOutcome::Connected(r) => r,
        ironrdp_connector::ConnectionOutcome::Redirected(r) => return Ok(Established::Redirected(r)),
    };
    channels.udp = udp;

    Ok(Established::Connected(Box::new((framed, result, channels))))
}

/// Connects, following the server's redirections (at most a few: a loop would never end).
async fn establish_following(
    p: &RdpParams,
    prompter: &HostKeyPrompter,
    mut redirect: Option<Box<ServerRedirectionPdu>>,
) -> AppResult<(Framed, ironrdp_connector::ConnectionResult, Channels)> {
    for _ in 0..MAX_REDIRECTIONS {
        match establish(p.clone(), prompter.clone(), redirect.as_deref()).await? {
            Established::Connected(c) => return Ok(*c),
            Established::Redirected(r) => {
                log::info!("RDP : redirection pendant la connexion : {r:?}");
                redirect = Some(r);
            }
        }
    }
    Err(AppError::Conn(tr!("le serveur RDP redirige la connexion en boucle", "the RDP server keeps redirecting the connection")))
}

const MAX_REDIRECTIONS: usize = 4;

async fn accept_viewers(listener: TcpListener, want: String, cmd: mpsc::UnboundedSender<Cmd>) {
    use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
    use tokio_tungstenite::tungstenite::http::StatusCode;
    while let Ok((sock, _)) = listener.accept().await {
        let _ = sock.set_nodelay(true);
        let want = want.clone();
        #[allow(clippy::result_large_err)]
        let check = move |req: &Request, resp: Response| -> Result<Response, ErrorResponse> {
            if req.uri().path() != want {
                let mut e = ErrorResponse::new(Some("forbidden".into()));
                *e.status_mut() = StatusCode::FORBIDDEN;
                return Err(e);
            }
            Ok(resp)
        };
        if let Ok(ws) = tokio_tungstenite::accept_hdr_async(sock, check).await
            && cmd.send(Cmd::Viewer(Box::new(ws))).is_err()
        {
            break;
        }
    }
}

