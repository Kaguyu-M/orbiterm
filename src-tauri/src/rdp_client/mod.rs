//! Embedded RDP client (IronRDP): the remote desktop is drawn inside the Orbiterm tab.
//!
//! The RDP connection (TCP → TLS → CredSSP/NLA → active session) runs in the backend.
//! The tab's canvas talks to it through a WebSocket bound to 127.0.0.1 with a random token
//! (like the VNC bridge):
//! - backend → tab (binary): `1` rect (x, y, w, h: u16 LE, then RGBA), `2` desktop size (w, h),
//!   `3` cursor (hot x, hot y, w, h, RGBA), `4` default cursor, `5` hidden cursor,
//!   `8` end of a frame (time in ms: u32 LE);
//!   with the graphics pipeline composited by the tab, the surface commands of [crate::rdp_gpu];
//! - backend → tab (JSON text): `{"t":"clip","s":…}` text copied on the remote computer,
//!   `{"t":"udp","on":…}` the picture travels over the UDP transport (see [crate::rdp_udp]) or not;
//! - tab → backend (JSON text): keyboard scancodes, mouse, wheel, resize, Ctrl+Alt+Del,
//!   local clipboard text, frame acknowledgement, `{"t":"g","on":…}` graphics pipeline composited
//!   by the tab or not (answered with the mode in use, same message).
//!
//! Frames are paced by the tab: the next one is only sent once the previous one has been drawn
//! (`{"t":"a"}`). Meanwhile the changed areas accumulate, so a slow display skips images
//! instead of falling behind the remote desktop.
//!
//! Static channels: CLIPRDR (shared clipboard, text) and RDPDR (one shared local folder).
//!
//! The server certificate is checked "trust on first use" (file `rdp_known_hosts`),
//! like SSH host keys. Passwords only travel inside CredSSP; nothing is written to disk.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use ironrdp_connector::connection_activation::ConnectionActivationState;
use ironrdp_connector::{BitmapConfig, ClientConnector, ConnectorErrorKind, Credentials, DesktopSize, ServerName};
use ironrdp_core::WriteBuf;
use ironrdp_displaycontrol::client::DisplayControlClient;
use ironrdp_displaycontrol::pdu::MonitorLayoutEntry;
use ironrdp_dvc::DrdynvcClient;
use ironrdp_egfx::client::GraphicsPipelineClient;
use ironrdp_graphics::image_processing::PixelFormat;
use ironrdp_pdu::geometry::InclusiveRectangle;
use ironrdp_pdu::input::fast_path::{FastPathInputEvent, KeyboardFlags, SynchronizeFlags};
use ironrdp_pdu::input::mouse::PointerFlags;
use ironrdp_pdu::input::MousePdu;
use ironrdp_pdu::rdp::capability_sets::{client_codecs_capabilities, MajorPlatformType};
use ironrdp_pdu::rdp::client_info::{PerformanceFlags, TimezoneInfo};
use ironrdp_session::image::DecodedImage;
use ironrdp_session::{fast_path, ActiveStageBuilder, ActiveStageOutput};
use ironrdp_connector::connection_activation::ConnectionActivationSequence;
use ironrdp_connector::{Sequence as _, Written};
use ironrdp_tokio::{split_tokio_framed, FramedWrite as _};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

use ironrdp_cliprdr::CliprdrClient;
use ironrdp_cliprdr::pdu::{ClipboardFormat, FormatDataResponse};
use ironrdp_rdpdr::Rdpdr;

use crate::error::{AppError, AppResult};
use crate::rdp_channels::{self, CF_UNICODETEXT, ClipEvent};
use crate::known_hosts::HostKeyStatus;
use crate::rdp_udp::Out;
use crate::ssh::{CloseSink, HostKeyPrompter, HostKeyQuestion, ended};
use ironrdp_pdu::rdp::server_redirection::{ServerRedirectionFlags, ServerRedirectionPdu};

#[derive(Clone)]
pub struct RdpParams {
    pub host: String,
    pub port: u16,
    /// Name the certificate is recorded under (the real target, even through an SSH gateway).
    pub cert_host: String,
    pub cert_port: u16,
    pub username: String,
    pub password: String,
    pub domain: Option<String>,
    pub width: u16,
    pub height: u16,
    pub known_hosts: PathBuf,
    /// shared clipboard (text)
    pub clipboard: bool,
    /// local folder shared with the remote computer
    pub share_dir: Option<PathBuf>,
    /// play the remote computer's sound in the tab
    pub sound: bool,
    /// monitors of this computer (multi-monitor session): x, y, width, height, primary
    pub monitors: Vec<(i32, i32, u32, u32, bool)>,
    /// Remote Desktop Gateway the connection goes through (HTTPS)
    pub gateway: Option<RdGateway>,
    /// image quality against responsiveness (session option rdp_quality)
    pub quality: Quality,
    /// display scale of this computer in % (125, 150…), 100 = none (session option rdp_scale)
    pub scale: u32,
    /// file of the persistent bitmap cache (session option rdp_cache = "0" turns it off)
    pub bitmap_cache: Option<PathBuf>,
    /// offer the UDP transport (session option rdp_udp = "0" turns it off); TCP otherwise
    pub udp: bool,
}

/// Session option "rdp_quality": what the server is asked to send.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Quality {
    /// LAN when the server answers fast, slow link otherwise (VPN, Internet, RD gateway)
    #[default]
    Auto,
    /// best picture: 32-bit colours, wallpaper, smoothed fonts
    Lan,
    /// lighter traffic: no wallpaper, no font smoothing, no animations (16-bit colours without
    /// the graphics pipeline)
    Slow,
}

impl Quality {
    pub fn parse(s: &str) -> Self {
        match s {
            "lan" => Quality::Lan,
            "slow" => Quality::Slow,
            _ => Quality::Auto,
        }
    }
}

/// Above this TCP connect time the link is treated as slow: a LAN, even over Wi-Fi, answers in
/// well under 40 ms; a VPN or the Internet usually above.
const SLOW_LINK_RTT: Duration = Duration::from_millis(40);

/// Whether the slow-link profile applies: `rtt` is the TCP connect time (None through a gateway).
fn slow_link(q: Quality, rtt: Option<Duration>) -> bool {
    match q {
        Quality::Lan => false,
        Quality::Slow => true,
        Quality::Auto => rtt.is_none_or(|d| d > SLOW_LINK_RTT),
    }
}

/// Remote Desktop Gateway (MS-TSGU): the RDP connection is carried over HTTPS.
#[derive(Clone)]
pub struct RdGateway {
    /// host[:port] (443 by default)
    pub endpoint: String,
    pub username: String,
    pub password: String,
    /// accept a certificate that does not validate (self-signed gateway)
    pub insecure: bool,
}

type Stream = Box<dyn AsyncReadWrite + Unpin + Send + Sync>;

/// Deadline of each step before the certificate question (negotiation, TLS upgrade).
const NEGOTIATION_TIMEOUT: Duration = Duration::from_secs(20);

/// Opens the transport to the RDP server: a TCP connection, or a tunnel through the gateway.
/// Also returns the TCP connect time (round trip) and the server's address, None through a gateway.
async fn open_transport(p: &RdpParams) -> AppResult<(Stream, SocketAddr, Option<Duration>, Option<SocketAddr>)> {
    let Some(gw) = &p.gateway else {
        let unreachable = || AppError::Conn(tr!("{}:{} ne répond pas", "{}:{} does not answer", p.host, p.port));
        let started = std::time::Instant::now();
        let (stream, rtt) = tokio::time::timeout(Duration::from_secs(15), async {
            // name resolution apart, so that a slow DNS answer is not taken for a slow link
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((p.host.as_str(), p.port))
                .await
                .map_err(|e| AppError::Conn(format!("{}:{} : {e}", p.host, p.port)))?
                .collect();
            let mut last = None;
            for a in addrs {
                let t0 = std::time::Instant::now();
                match TcpStream::connect(a).await {
                    Ok(s) => return Ok((s, t0.elapsed())),
                    Err(e) => last = Some(e),
                }
            }
            Err(match last {
                Some(e) => AppError::Conn(format!("{}:{} : {e}", p.host, p.port)),
                None => unreachable(),
            })
        })
        .await
        .map_err(|_| unreachable())??;
        log::info!("RDP {}:{} : connexion TCP en {:?} (total {:?})", p.host, p.port, rtt, started.elapsed());
        let _ = stream.set_nodelay(true);
        // a dead link (Wi-Fi lost, the other computer slept) is noticed in about 30 s
        // instead of the system's 2 hours: the tab can then reconnect
        let keepalive = socket2::TcpKeepalive::new().with_time(Duration::from_secs(15)).with_interval(Duration::from_secs(3));
        if let Err(e) = socket2::SockRef::from(&stream).set_tcp_keepalive(&keepalive) {
            log::warn!("RDP : keepalive TCP impossible : {e}");
        }
        let addr = stream.local_addr()?;
        let peer = stream.peer_addr().ok();
        return Ok((Box::new(stream), addr, Some(rtt), peer));
    };
    use ironrdp_mstsgu::{GwClient, GwConnectTarget, GwErrorKind};
    let target = GwConnectTarget {
        gw_endpoint: gw.endpoint.clone(),
        gw_user: gw.username.clone(),
        gw_pass: gw.password.clone(),
        smart_card: None,
        server: p.host.clone(),
    };
    let validation = if gw.insecure {
        ironrdp_tls::CertificateValidation::DangerouslyAcceptInvalidCertificate
    } else {
        ironrdp_tls::CertificateValidation::Strict
    };
    let name = hostname_for_gateway();
    let r = tokio::time::timeout(
        Duration::from_secs(30),
        GwClient::connect_with_port_and_certificate_validation(&target, &name, p.port, validation, None),
    )
    .await
    .map_err(|_| AppError::Conn(tr!("passerelle {} : délai dépassé", "gateway {}: timed out", gw.endpoint)))?;
    match r {
        Ok((client, addr)) => Ok((Box::new(client), addr, None, None)),
        Err(e) => Err(match e.kind() {
            GwErrorKind::HttpStatus(401) | GwErrorKind::HttpStatus(403) => AppError::JumpAuthFailed,
            kind => {
                // the root cause is at the end of the source chain
                let mut detail = e.to_string();
                let mut src = std::error::Error::source(&e);
                while let Some(x) = src {
                    detail = x.to_string();
                    src = x.source();
                }
                let cert = !gw.insecure
                    && ["certif", "trust", "verif", "untrusted"].iter().any(|w| format!("{e} {detail}").to_lowercase().contains(w));
                AppError::Conn(if cert {
                    tr!(
                        "passerelle {} : certificat non reconnu ({detail}) — option « Accepter le certificat de la passerelle » si tu lui fais confiance",
                        "gateway {}: certificate not recognised ({detail}) — option “Accept the gateway certificate” if you trust it",
                        gw.endpoint
                    )
                } else if matches!(kind, GwErrorKind::Custom) {
                    tr!("passerelle {} : {detail}", "gateway {}: {detail}", gw.endpoint)
                } else {
                    tr!("passerelle {} : {kind} ({detail})", "gateway {}: {kind} ({detail})", gw.endpoint)
                })
            }
        }),
    }
}

/// Hexadecimal dump (16 bytes per line) of the first `max` bytes, for diagnostics.
fn hex_dump(data: &[u8], max: usize) -> String {
    data[..data.len().min(max)]
        .chunks(16)
        .enumerate()
        .map(|(i, c)| format!("{:04x}: {}", i * 16, c.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")))
        .collect::<Vec<_>>()
        .join("\n")
}

fn hostname_for_gateway() -> String {
    std::env::var(if cfg!(windows) { "COMPUTERNAME" } else { "HOSTNAME" }).unwrap_or_else(|_| "orbiterm".into())
}

/// Remote desktop spanning `monitors` (physical pixels of this computer): its size and the
/// monitor layout sent to the server, where the primary monitor starts at (0, 0).
pub fn monitor_layout(monitors: &[(i32, i32, u32, u32, bool)]) -> Option<(u16, u16, Vec<ironrdp_pdu::gcc::Monitor>)> {
    use ironrdp_pdu::gcc::{Monitor, MonitorFlags};
    let (px, py) = monitors.iter().find(|m| m.4).or(monitors.first()).map(|m| (m.0, m.1))?;
    let mut out: Vec<Monitor> = monitors
        .iter()
        .map(|&(x, y, w, h, primary)| Monitor {
            left: x - px,
            top: y - py,
            right: x - px + w as i32 - 1,
            bottom: y - py + h as i32 - 1,
            flags: if primary { MonitorFlags::PRIMARY } else { MonitorFlags::empty() },
        })
        .collect();
    // exactly one primary monitor (the first one when the system does not say)
    if !out.iter().any(|m| m.flags.contains(MonitorFlags::PRIMARY)) {
        out[0].flags = MonitorFlags::PRIMARY;
    }
    let (l, t) = (out.iter().map(|m| m.left).min()?, out.iter().map(|m| m.top).min()?);
    let (r, b) = (out.iter().map(|m| m.right).max()?, out.iter().map(|m| m.bottom).max()?);
    let (w, h) = ((r - l + 1).clamp(200, 8192) as u16, (b - t + 1).clamp(200, 8192) as u16);
    Some((w, h, out))
}

fn yes() -> bool {
    true
}

/// Messages from the tab.
#[derive(Deserialize, Debug)]
#[serde(tag = "t")]
enum WsIn {
    /// scancode (set 1); 0xE0xx = extended key
    #[serde(rename = "k")]
    Key { sc: u16, up: bool },
    #[serde(rename = "m")]
    Move { x: u16, y: u16 },
    /// button 0 left, 1 middle, 2 right
    #[serde(rename = "b")]
    Button { b: u8, down: bool, x: u16, y: u16 },
    #[serde(rename = "w")]
    Wheel { d: i16, #[serde(default)] h: bool, x: u16, y: u16 },
    /// new size of the tab; `s`: display scale in % (0 = unchanged)
    #[serde(rename = "r")]
    Resize { w: u16, h: u16, #[serde(default)] s: u32 },
    /// lock keys state (focus)
    #[serde(rename = "s")]
    Sync { caps: bool, num: bool, scroll: bool },
    #[serde(rename = "cad")]
    CtrlAltDel,
    /// text typed as Unicode key events (paste of the local clipboard)
    #[serde(rename = "u")]
    Text { s: String },
    /// the local clipboard changed (text)
    #[serde(rename = "clip")]
    Clip { s: String },
    /// the last frame has been drawn: the next one may be sent; `n`: frames of the graphics
    /// pipeline shown since the tab took it over (composited by the tab)
    #[serde(rename = "a")]
    Ack {
        #[serde(default)]
        n: u64,
    },
    /// the tab composites the graphics pipeline itself (WebCodecs + WebGL), or no longer can
    #[serde(rename = "g")]
    Gpu {
        on: bool,
        /// why the tab cannot (logged)
        #[serde(default)]
        why: String,
        /// the tab decodes H.264 itself (WebCodecs with a hardware decoder); false: decoded here
        /// and sent as YUV planes (Windows without a hardware decoder, see crate::rdp_gpu)
        #[serde(default = "yes")]
        dec: bool,
    },
}

enum Cmd {
    In(WsIn),
    Viewer(Box<tokio_tungstenite::WebSocketStream<TcpStream>>),
    Close,
}

pub struct RdpSession {
    port: u16,
    token: String,
    cmd: mpsc::UnboundedSender<Cmd>,
    pub desktop: (u16, u16),
}

impl RdpSession {
    pub fn url(&self) -> String {
        format!("ws://127.0.0.1:{}/{}", self.port, self.token)
    }

    /// A key typed while the system shortcuts are captured (full screen, see keyhook).
    pub fn key(&self, sc: u16, up: bool) {
        let _ = self.cmd.send(Cmd::In(WsIn::Key { sc, up }));
    }

    pub fn ctrl_alt_del(&self) {
        let _ = self.cmd.send(Cmd::In(WsIn::CtrlAltDel));
    }

    pub fn close(&self) {
        let _ = self.cmd.send(Cmd::Close);
    }
}

impl Drop for RdpSession {
    fn drop(&mut self) {
        // the session thread shuts down gracefully and stops its runtime (viewer bridge included)
        let _ = self.cmd.send(Cmd::Close);
    }
}

mod active;
mod certs;
mod connection;

use active::*;
pub use certs::*;
pub use connection::*;

#[cfg(test)]
mod tests {
    #[test]
    fn a_lost_update_asks_for_the_whole_picture_then_less_and_less_often() {
        let t = std::time::Instant::now();
        let at = |s: u64| t + Duration::from_secs(s);
        let mut r = Repair::new();
        assert!(!r.due(0, at(0)));
        assert!(r.due(1, at(1)));
        assert!(!r.due(1, at(2)), "already repaired");
        assert!(!r.due(5, at(2)), "too soon");
        assert!(r.due(5, at(3)));
        assert!(!r.due(6, at(8)));
        assert!(r.due(6, at(9)));
        // the graphics channel was opened again: its count starts over
        assert!(!r.due(0, at(100)));
        assert!(r.due(1, at(101)));
    }

    #[test]
    fn a_silent_close_is_a_lost_link_when_the_picture_is_on_udp() {
        assert!(closed_by_server(true).is_err());
        let (ended, _) = crate::ssh::split_reason(closed_by_server(false).unwrap());
        assert!(ended, "xrdp logoff: the tab may close");
    }

    #[test]
    fn tab_messages() {
        use super::WsIn;
        let p = |s: &str| serde_json::from_str::<WsIn>(s).map_err(|e| e.to_string());
        assert!(matches!(p(r#"{"t":"a"}"#), Ok(WsIn::Ack { n: 0 })), "{:?}", p(r#"{"t":"a"}"#));
        assert!(matches!(p(r#"{"t":"a","n":7}"#), Ok(WsIn::Ack { n: 7 })));
        assert!(matches!(p(r#"{"t":"g","on":true}"#), Ok(WsIn::Gpu { on: true, .. })));
    }

    #[test]
    fn multi_monitor_layout() {
        use ironrdp_pdu::gcc::MonitorFlags;
        assert!(super::monitor_layout(&[]).is_none());
        // a 1280x1024 monitor on the left of the 1920x1080 primary, lower by 100 px
        let (w, h, m) = super::monitor_layout(&[(-1280, 100, 1280, 1024, false), (0, 0, 1920, 1080, true)]).unwrap();
        assert_eq!((w, h), (3200, 1124));
        assert_eq!((m[0].left, m[0].top, m[0].right, m[0].bottom), (-1280, 100, -1, 1123));
        assert_eq!((m[1].left, m[1].top, m[1].right, m[1].bottom), (0, 0, 1919, 1079));
        assert!(m[1].flags.contains(MonitorFlags::PRIMARY) && !m[0].flags.contains(MonitorFlags::PRIMARY));
        // no primary reported: the first monitor becomes the primary, at (0, 0)
        let (_, _, m) = super::monitor_layout(&[(1920, 0, 1920, 1080, false), (3840, 0, 1920, 1080, false)]).unwrap();
        assert_eq!((m[0].left, m[1].left), (0, 1920));
        assert!(m[0].flags.contains(MonitorFlags::PRIMARY));
    }

    use super::*;

    #[test]
    fn readable_errors() {
        assert_eq!(
            super::readable(r"[write all @ C:\x\ironrdp-async-0.12.0\src\framed.rs:314] custom error"),
            "la connexion a été coupée pendant l'ouverture de la session"
        );
        assert_eq!(super::readable("[read frame @ a.rs:1] connection reset"), "connection reset");
        assert_eq!(super::readable("licence [MS-RDPELE] refusée"), "licence [MS-RDPELE] refusée");
    }

    #[test]
    fn slow_link_profile() {
        let ms = |n| Some(Duration::from_millis(n));
        assert!(!slow_link(Quality::Auto, ms(2)));
        assert!(!slow_link(Quality::Auto, ms(25))); // home Wi-Fi
        assert!(slow_link(Quality::Auto, ms(60)));
        assert!(slow_link(Quality::Auto, None)); // RD gateway
        assert!(!slow_link(Quality::Lan, ms(200)));
        assert!(slow_link(Quality::Slow, ms(1)));
        assert_eq!(Quality::parse("slow"), Quality::Slow);
        assert_eq!(Quality::parse(""), Quality::Auto);
    }

    /// Over a VPN the slow-link profile applies; with 16-bit colours xrdp gave up the graphics
    /// pipeline (H.264, RemoteFX) for bitmap updates, so the colours stay 32-bit with it.
    #[test]
    fn slow_link_keeps_the_graphics_pipeline() {
        let p = RdpParams {
            host: "h".into(),
            port: 3389,
            cert_host: "h".into(),
            cert_port: 3389,
            username: "u".into(),
            password: String::new(),
            domain: None,
            width: 1280,
            height: 720,
            known_hosts: PathBuf::from("k"),
            clipboard: false,
            share_dir: None,
            sound: false,
            monitors: Vec::new(),
            gateway: None,
            quality: Quality::Slow,
            scale: 100,
            bitmap_cache: None,
            udp: false,
        };
        let slow = super::connector_config(&p, true).unwrap();
        assert_eq!(slow.bitmap.as_ref().map(|b| b.color_depth), Some(if super::gfx_enabled() { 32 } else { 16 }));
        assert!(slow.performance_flags.contains(PerformanceFlags::DISABLE_WALLPAPER));
        let lan = super::connector_config(&p, false).unwrap();
        assert_eq!(lan.bitmap.as_ref().map(|b| b.color_depth), Some(32));
    }

    #[test]
    fn dirty_areas() {
        let rect = |l, t, r, b| InclusiveRectangle { left: l, top: t, right: r, bottom: b };
        let mut d = Dirty::default();
        assert!(d.is_empty());
        // a clock in a corner and a cursor far away stay two small areas
        d.add(&rect(1800, 0, 1900, 20));
        d.add(&rect(100, 900, 110, 920));
        assert_eq!(d.0.len(), 2);
        // tiles of the same window merge into one area
        for x in 0..10u16 {
            d.add(&rect(400 + x * 64, 300, 463 + x * 64, 363));
        }
        assert_eq!(d.0.len(), 3);
        assert!(d.0.contains(&(400, 300, 1039, 363)));
        // an area that covers the others swallows them
        d.add(&rect(0, 0, 1919, 1079));
        assert_eq!(d.take(), vec![(0, 0, 1919, 1079)]);
        assert!(d.is_empty());
        // many scattered areas fall back to their bounding box
        for i in 0..30u16 {
            d.add(&rect(i * 300 % 1900, i * 400 % 1000, i * 300 % 1900 + 3, i * 400 % 1000 + 3));
        }
        assert!(d.0.len() <= Dirty::MAX);
        d.all(800, 600);
        assert_eq!(d.take(), vec![(0, 0, 799, 599)]);
    }

    #[test]
    fn rect_is_opaque() {
        let image = DecodedImage::new(PixelFormat::RgbA32, 4, 2);
        let m = rect_message(&image, (1, 0, 2, 1)).unwrap();
        assert_eq!(&m[..9], &[1, 1, 0, 0, 0, 2, 0, 2, 0]);
        assert_eq!(m.len(), 9 + 2 * 2 * 4);
        assert!(m[9..].chunks(4).all(|p| p[3] == 0xff));
        assert!(rect_message(&image, (4, 0, 5, 1)).is_none());
    }

    #[test]
    fn certificates_tofu() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("rdp_known_hosts");
        let fp = fingerprint(b"public key");
        assert!(fp.starts_with("SHA256:"));
        assert_eq!(cert_check(&p, "Srv", 3389, &fp), HostKeyStatus::Unknown);
        cert_learn(&p, "Srv", 3389, &fp).unwrap();
        assert_eq!(cert_check(&p, "srv", 3389, &fp), HostKeyStatus::Known);
        assert_eq!(cert_check(&p, "srv", 3390, &fp), HostKeyStatus::Unknown);
        let other = fingerprint(b"other key");
        assert_eq!(cert_check(&p, "srv", 3389, &other), HostKeyStatus::Changed);
        cert_learn(&p, "srv", 3389, &other).unwrap();
        assert_eq!(cert_check(&p, "srv", 3389, &other), HostKeyStatus::Known);
        assert_eq!(std::fs::read_to_string(&p).unwrap().lines().count(), 1);
    }

    #[test]
    fn input_mapping() {
        let k = |json: &str| input_events(serde_json::from_str(json).unwrap());
        match k(r#"{"t":"k","sc":57427,"up":true}"#).as_slice() {
            [FastPathInputEvent::KeyboardEvent(f, 0x53)] => {
                assert!(f.contains(KeyboardFlags::EXTENDED) && f.contains(KeyboardFlags::RELEASE))
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(k(r#"{"t":"cad"}"#).len(), 6);
        // text: Enter becomes a real key, other characters Unicode events (press + release)
        let ev = k(r#"{"t":"u","s":"é\r\n"}"#);
        assert_eq!(ev.len(), 4);
        assert!(matches!(ev[0], FastPathInputEvent::UnicodeKeyboardEvent(_, 0xe9)));
        assert!(matches!(ev[2], FastPathInputEvent::KeyboardEvent(_, 0x1c)));
        match k(r#"{"t":"w","d":-120,"x":1,"y":2}"#).as_slice() {
            [FastPathInputEvent::MouseEvent(m)] => {
                assert!(m.flags.contains(PointerFlags::VERTICAL_WHEEL));
                assert_eq!(m.number_of_wheel_rotation_units, -120);
            }
            other => panic!("{other:?}"),
        }
    }
}
