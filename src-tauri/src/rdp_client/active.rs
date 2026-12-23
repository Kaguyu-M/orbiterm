//! Active session: frames sent to the tab, input from the tab, channels, reactivation.

use super::*;

/// Typed text ("Coller le texte"): keyboard events sent per tick of the session loop (10 ms).
/// Thousands of events at once overflow the input of the remote program (letters were lost in
/// the Windows run box); 8 events = 4 characters every 10 ms, about 400 characters a second.
const TYPING_EVENTS_PER_TICK: usize = 8;

/// Frame acknowledgements of the graphics pipeline held longer than this are sent anyway
/// (a tab that stopped drawing: window minimized, page busy).
const ACK_HOLD_MAX: Duration = Duration::from_millis(250);
/// Same, for frames the tab composites: it decodes every one of them, so it is never far behind.
const GPU_ACK_HOLD_MAX: Duration = Duration::from_millis(1000);

/// The frame acknowledgements held by the graphics pipeline, encoded for the server.
fn take_frame_acks(stage: &mut ironrdp_session::ActiveStage, keep: usize) -> Result<Out, String> {
    let Some(mut gfx) = stage.get_dvc_mut::<GraphicsPipelineClient>() else {
        return Ok(Out::Nothing);
    };
    if gfx.processor().held_frame_acks() <= keep {
        return Ok(Out::Nothing);
    }
    let id = gfx.channel_id();
    let acks = gfx.processor_mut().take_frame_acks(keep, ironrdp_egfx::pdu::QueueDepth::Unavailable);
    let msgs = ironrdp_dvc::encode_dvc_messages(id, acks, ironrdp_svc::ChannelFlags::empty()).map_err(|e| e.to_string())?;
    crate::rdp_udp::route(stage, id, msgs)
}

/// Sends what [crate::rdp_udp::route] encoded, on TCP or through the UDP tunnel.
async fn send_out<W: ironrdp_tokio::FramedWrite>(
    out: Out,
    writer: &mut W,
    udp: Option<&crate::rdp_udp::Link>,
) -> Result<(), String> {
    match out {
        Out::Nothing => Ok(()),
        Out::Tcp(f) => writer.write_all(&f).await.map_err(|e| e.to_string()),
        Out::Udp(pdus) => {
            let udp = udp.ok_or_else(|| tr!("canal routé vers un transport UDP fermé", "channel routed to a closed UDP transport"))?;
            for pdu in pdus {
                udp.send(pdu).await.map_err(|e| tr!("transport UDP : {e}", "UDP transport: {e}"))?;
            }
            Ok(())
        }
    }
}

/// Graphics pipeline composited by the tab (`on`) or here: switches through a protocol reset
/// (the server sends the whole desktop again). With the mode already in use and `on`, the reset
/// alone (a new tab needs the whole desktop). Returns the bytes to send and whether the reset was
/// requested (else they only hold frame acknowledgements and the mode stays), `None` when
/// there is nothing to send; `Err` while the channel is not ready. `force`: reset even when
/// nothing changes (see [Repair]).
fn gpu_switch(stage: &mut ironrdp_session::ActiveStage, on: bool, force: bool, tab_dec: bool) -> Result<Option<(Out, bool)>, ()> {
    let Some(mut gfx) = stage.get_dvc_mut::<GraphicsPipelineClient>() else {
        return Ok(None);
    };
    // ready: capabilities confirmed and a first frame received (the server's start is over)
    if !gfx.processor().is_active() || gfx.processor().total_frames_decoded() == 0 {
        return Err(());
    }
    let id = gfx.channel_id();
    let p = gfx.processor_mut();
    let reset = p.gpu_passthrough() != on || on || force;
    if !reset {
        return Ok(None);
    }
    // where H.264 is decoded: the reset below makes the server start again from a key picture
    // (Linux: always here, WebKitGTK has no H.264 decoder)
    if on {
        p.set_tab_decodes_avc(tab_dec && cfg!(windows));
    }
    // the frames received so far are acknowledged first: the server answers a reset only once
    // no frame waits for its acknowledgement
    let mut msgs = p.take_frame_acks(0, ironrdp_egfx::pdu::QueueDepth::Unavailable);
    let pdu = if p.gpu_passthrough() == on { p.request_protocol_reset() } else { p.request_gpu_passthrough(on) };
    let switched = pdu.is_some();
    if let Some(pdu) = pdu {
        msgs.push(Box::new(pdu));
    }
    if msgs.is_empty() {
        return Ok(None);
    }
    let frame = ironrdp_dvc::encode_dvc_messages(id, msgs, ironrdp_svc::ChannelFlags::empty())
        .ok()
        .and_then(|m| crate::rdp_udp::route(stage, id, m).ok());
    Ok(frame.map(|f| (f, switched)))
}

/// Picture updates that could not be decoded leave a wrong picture behind: the server believes
/// they were shown, and only sends what changes next on top of them. Decides when to ask it for
/// the whole desktop again: soon after the first loss, then less and less often (a server whose
/// updates never decode must not make the picture restart all the time).
pub(super) struct Repair {
    seen: u64,
    delay: Duration,
    next: Option<std::time::Instant>,
}

impl Repair {
    pub(super) fn new() -> Self {
        Self { seen: 0, delay: Duration::from_secs(2), next: None }
    }

    /// `dropped`: updates lost since the graphics channel opened.
    pub(super) fn due(&mut self, dropped: u64, now: std::time::Instant) -> bool {
        // a new channel counts from zero again
        self.seen = self.seen.min(dropped);
        if dropped == self.seen || self.next.is_some_and(|t| now < t) {
            return false;
        }
        self.seen = dropped;
        self.next = Some(now + self.delay);
        self.delay = (self.delay * 3).min(Duration::from_secs(300));
        true
    }
}

/// The server closed the TCP connection without a word. Alone it is a normal end (logoff on
/// xrdp). With the picture on UDP it is a lost link: when its UDP transport fails, Windows drops
/// the session's TCP connection as well, and the session itself goes on over there.
pub(super) fn closed_by_server(on_udp: bool) -> Result<String, String> {
    if on_udp {
        Err(crate::rdp_udp::lost())
    } else {
        Ok(ended(tr!("session RDP fermée par le serveur", "RDP session closed by the server")))
    }
}

fn gpu_on(stage: &ironrdp_session::ActiveStage) -> bool {
    stage.get_dvc::<GraphicsPipelineClient>().is_some_and(|g| g.processor().gpu_passthrough())
}

type Sink = futures_util::stream::SplitSink<tokio_tungstenite::WebSocketStream<TcpStream>, Message>;

/// Inclusive left, top, right, bottom.
type Area = (u16, u16, u16, u16);

fn pixels((l, t, r, b): Area) -> u64 {
    (u64::from(r.saturating_sub(l)) + 1) * (u64::from(b.saturating_sub(t)) + 1)
}

fn union(a: Area, b: Area) -> Area {
    (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
}

/// Areas of the desktop changed since the last frame sent to the tab.
///
/// Areas are merged when their union holds few pixels that did not change: two small
/// updates far apart (a clock and a cursor) stay two small images instead of one that
/// spans the whole desktop.
#[derive(Default)]
pub(super) struct Dirty(pub(super) Vec<Area>);

impl Dirty {
    /// pixels a merge may add before two areas are kept apart
    const SLACK: u64 = 16 * 1024;
    pub(super) const MAX: usize = 24;

    pub(super) fn add(&mut self, r: &InclusiveRectangle) {
        self.push((r.left, r.top, r.right, r.bottom));
    }
    fn push(&mut self, mut n: Area) {
        while let Some(i) = self.0.iter().position(|&o| pixels(union(o, n)) <= pixels(o) + pixels(n) + Self::SLACK) {
            n = union(self.0.swap_remove(i), n);
        }
        self.0.push(n);
        if self.0.len() > Self::MAX {
            let all = self.0.iter().copied().reduce(union);
            self.0.clear();
            self.0.extend(all);
        }
    }
    pub(super) fn all(&mut self, w: u16, h: u16) {
        self.0.clear();
        if w > 0 && h > 0 {
            self.0.push((0, 0, w - 1, h - 1));
        }
    }
    fn clear(&mut self) {
        self.0.clear();
    }
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(super) fn take(&mut self) -> Vec<Area> {
        std::mem::take(&mut self.0)
    }
}

pub(super) fn rect_message(image: &DecodedImage, (l, t, r, b): (u16, u16, u16, u16)) -> Option<Vec<u8>> {
    let (iw, ih) = (image.width(), image.height());
    if iw == 0 || ih == 0 || l >= iw || t >= ih {
        return None;
    }
    let (r, b) = (r.min(iw - 1), b.min(ih - 1));
    let (w, h) = (r - l + 1, b - t + 1);
    let stride = image.stride();
    let data = image.data();
    let mut out = Vec::with_capacity(9 + usize::from(w) * usize::from(h) * 4);
    out.push(1u8);
    for v in [l, t, w, h] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for y in t..=b {
        let start = usize::from(y) * stride + usize::from(l) * 4;
        out.extend_from_slice(&data[start..start + usize::from(w) * 4]);
    }
    // opaque: the alpha of the decoded image is not meaningful
    for px in out[9..].as_chunks_mut::<4>().0 {
        px[3] = 0xff;
    }
    Some(out)
}

/// Message 9: network characteristics measured by the server (average round trip in ms,
/// bandwidth in kbit/s, 0 when unknown).
fn link_message(rtt_ms: u32, kbps: u32) -> Vec<u8> {
    let mut m = vec![9u8];
    m.extend_from_slice(&rtt_ms.to_le_bytes());
    m.extend_from_slice(&kbps.to_le_bytes());
    m
}

fn size_message(w: u16, h: u16) -> Vec<u8> {
    let mut m = vec![2u8];
    m.extend_from_slice(&w.to_le_bytes());
    m.extend_from_slice(&h.to_le_bytes());
    m
}

fn key(sc: u16, up: bool) -> FastPathInputEvent {
    let mut flags = KeyboardFlags::empty();
    if up {
        flags |= KeyboardFlags::RELEASE;
    }
    if sc & 0xff00 == 0xe000 {
        flags |= KeyboardFlags::EXTENDED;
    }
    FastPathInputEvent::KeyboardEvent(flags, (sc & 0xff) as u8)
}

pub(super) fn input_events(m: WsIn) -> Vec<FastPathInputEvent> {
    match m {
        WsIn::Key { sc, up } => vec![key(sc, up)],
        WsIn::Move { x, y } => vec![FastPathInputEvent::MouseEvent(MousePdu {
            flags: PointerFlags::MOVE,
            number_of_wheel_rotation_units: 0,
            x_position: x,
            y_position: y,
        })],
        WsIn::Button { b, down, x, y } => {
            let mut flags = match b {
                0 => PointerFlags::LEFT_BUTTON,
                1 => PointerFlags::MIDDLE_BUTTON_OR_WHEEL,
                _ => PointerFlags::RIGHT_BUTTON,
            };
            if down {
                flags |= PointerFlags::DOWN;
            }
            vec![FastPathInputEvent::MouseEvent(MousePdu { flags, number_of_wheel_rotation_units: 0, x_position: x, y_position: y })]
        }
        WsIn::Wheel { d, h, x, y } => vec![FastPathInputEvent::MouseEvent(MousePdu {
            flags: if h { PointerFlags::HORIZONTAL_WHEEL } else { PointerFlags::VERTICAL_WHEEL },
            number_of_wheel_rotation_units: d.clamp(-255, 255),
            x_position: x,
            y_position: y,
        })],
        WsIn::Sync { caps, num, scroll } => {
            let mut f = SynchronizeFlags::empty();
            f.set(SynchronizeFlags::CAPS_LOCK, caps);
            f.set(SynchronizeFlags::NUM_LOCK, num);
            f.set(SynchronizeFlags::SCROLL_LOCK, scroll);
            vec![FastPathInputEvent::SyncEvent(f)]
        }
        WsIn::CtrlAltDel => vec![key(0x1d, false), key(0x38, false), key(0xe053, false), key(0xe053, true), key(0x38, true), key(0x1d, true)],
        WsIn::Text { s } => s
            .replace("\r\n", "\r")
            .replace('\n', "\r")
            .encode_utf16()
            .take(20_000)
            .flat_map(|c| {
                if c == u16::from(b'\r') {
                    // Enter as a real key
                    [key(0x1c, false), key(0x1c, true)]
                } else {
                    [
                        FastPathInputEvent::UnicodeKeyboardEvent(KeyboardFlags::empty(), c),
                        FastPathInputEvent::UnicodeKeyboardEvent(KeyboardFlags::RELEASE, c),
                    ]
                }
            })
            .collect(),
        WsIn::Resize { .. } | WsIn::Clip { .. } | WsIn::Ack { .. } | WsIn::Gpu { .. } => vec![],
    }
}

/// Messages for the tab. They are written by a task of their own: a tab that reads slowly
/// never holds back the RDP session (keyboard, mouse, server traffic).
pub(super) struct Viewer {
    tx: mpsc::UnboundedSender<Message>,
    /// messages not written yet
    queued: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl Viewer {
    fn start(mut sink: Sink) -> Self {
        use std::sync::atomic::Ordering;
        let (tx, mut rx) = mpsc::unbounded_channel::<Message>();
        let queued = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let left = queued.clone();
        tokio::spawn(async move {
            while let Some(m) = rx.recv().await {
                let mut n = 1;
                let mut ok = sink.feed(m).await.is_ok();
                // everything already waiting goes out in one write
                while ok && let Ok(m) = rx.try_recv() {
                    n += 1;
                    ok = sink.feed(m).await.is_ok();
                }
                ok = ok && sink.flush().await.is_ok();
                left.fetch_sub(n, Ordering::Relaxed);
                if !ok {
                    break;
                }
            }
        });
        Viewer { tx, queued }
    }

    fn idle(&self) -> bool {
        self.queued.load(std::sync::atomic::Ordering::Relaxed) == 0
    }
}

fn emit(viewer: &mut Option<Viewer>, m: Message) {
    if let Some(v) = viewer {
        v.queued.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if v.tx.send(m).is_err() {
            *viewer = None;
        }
    }
}

/// Statistics joined to each frame end.
#[derive(Default, Clone, Copy)]
struct Wire {
    /// bytes received from the server
    bytes: u64,
    /// see [picture_mode]
    mode: u8,
}

/// Sends the changed areas as one frame, closed by the marker the tab acknowledges.
fn send_frame(viewer: &mut Option<Viewer>, image: &DecodedImage, dirty: &mut Dirty, started: std::time::Instant, wire: Wire) {
    for area in dirty.take() {
        if let Some(m) = rect_message(image, area) {
            emit(viewer, Message::binary(m));
        }
    }
    let mut end = vec![8u8];
    end.extend_from_slice(&(started.elapsed().as_millis() as u32).to_le_bytes());
    end.extend_from_slice(&((wire.bytes / 1024) as u32).to_le_bytes());
    end.push(wire.mode);
    emit(viewer, Message::binary(end));
}

/// Whether the Soft-Sync response switched dynamic channels to the reliable UDP tunnel.
fn udp_switched(stage: &mut ironrdp_session::ActiveStage) -> bool {
    stage
        .get_svc_processor::<ironrdp_dvc::DrdynvcClient>()
        .is_some_and(|d| d.switched_to_tunnel(ironrdp_dvc::pdu::SoftSyncTunnelType::RELIABLE_UDP))
}

/// One step of the Deactivation-Reactivation sequence (server-initiated, e.g. xrdp after
/// the logon, or after a resolution change).
///
/// IronRDP aborts on any share-data PDU it does not expect during the finalization
/// (xrdp sends some there); like mstsc, such PDUs are skipped and the sequence goes on.
async fn reactivation_step<S: ironrdp_tokio::FramedRead>(
    reader: &mut ironrdp_tokio::Framed<S>,
    activation: &mut ConnectionActivationSequence,
    buf: &mut WriteBuf,
    skipped: &mut u32,
    deferred: &mut Vec<Vec<u8>>,
) -> Result<Result<Written, String>, String> {
    loop {
        buf.clear();
        let Some(hint) = activation.next_pdu_hint() else {
            return activation.step_no_input(buf).map(Ok).map_err(|e| e.to_string());
        };
        let pdu = reader.read_by_hint(hint).await.map_err(|e| e.to_string())?;
        // the server ends the session instead of reactivating it: GNOME Remote Desktop after a
        // logoff sends Deactivate All then an error info. A deliberate end, not a lost link (no
        // automatic reconnection), handled like a Terminate of the active session.
        if let Some(info) = error_info(&pdu) {
            let reason = ironrdp_session::GracefulDisconnectReason::Other(info.description());
            let text = tr!("session RDP terminée : {reason}", "RDP session ended: {reason}");
            log::info!("RDP : fin de session pendant la réactivation : {reason}");
            return Ok(Err(if user_ended(&reason) { ended(text) } else { text }));
        }
        // virtual channel data (clipboard, drives…): handled once the session is active again
        if let Ok(ctx) = ironrdp_pdu::mcs::decode_send_data_indication(&pdu)
            && ctx.channel_id != activation.io_channel_id()
        {
            if deferred.len() < 1024 {
                deferred.push(pdu.to_vec());
            }
            continue;
        }
        let backup = activation.clone();
        match activation.step(&pdu, reader.last_read_at(), buf) {
            Ok(w) => return Ok(Ok(w)),
            Err(e)
                if *skipped < 256
                    && matches!(backup.connection_activation_state(), ConnectionActivationState::ConnectionFinalization { .. }) =>
            {
                log::warn!("RDP : PDU ignoré pendant la réactivation ({}) : {e}", describe_pdu(&pdu));
                #[cfg(debug_assertions)]
                eprintln!("RDP : PDU ignoré pendant la réactivation ({}) : {e}", describe_pdu(&pdu));
                *activation = backup;
                *skipped += 1;
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// Error info carried by a slow-path PDU (Set Error Info), unless it is ERRINFO_NONE.
fn error_info(pdu: &[u8]) -> Option<ironrdp_pdu::rdp::server_error_info::ErrorInfo> {
    use ironrdp_pdu::rdp::headers::{ShareControlPdu, ShareDataPdu};
    use ironrdp_pdu::rdp::server_error_info::{ErrorInfo, ProtocolIndependentCode};
    let ctx = ironrdp_pdu::mcs::decode_send_data_indication(pdu).ok()?;
    let ShareControlPdu::Data(h) = ironrdp_pdu::rdp::headers::decode_share_control(ctx).ok()?.pdu else {
        return None;
    };
    match h.share_data_pdu {
        ShareDataPdu::ServerSetErrorInfo(info) if info.0 != ErrorInfo::ProtocolIndependentCode(ProtocolIndependentCode::None) => {
            Some(info.0)
        }
        _ => None,
    }
}

/// Short description of a slow-path PDU, for the logs.
fn describe_pdu(pdu: &[u8]) -> String {
    use ironrdp_pdu::rdp::headers::ShareControlPdu;
    let d = ironrdp_pdu::mcs::decode_send_data_indication(pdu)
        .ok()
        .and_then(|ctx| ironrdp_pdu::rdp::headers::decode_share_control(ctx).ok())
        .map(|c| match c.pdu {
            ShareControlPdu::Data(h) => format!("{:?}", h.share_data_pdu),
            other => format!("{other:?}"),
        })
        .unwrap_or_else(|| format!("{} octets", pdu.len()));
    d.chars().take(80).collect()
}

/// The user left the remote session (logoff, "Disconnect" in the remote menu), as opposed
/// to an error, a timeout or another connection taking the session over.
fn user_ended(reason: &ironrdp_session::GracefulDisconnectReason) -> bool {
    use ironrdp_pdu::rdp::server_error_info::{ErrorInfo, ProtocolIndependentCode as C};
    use ironrdp_session::GracefulDisconnectReason as R;
    match reason {
        R::UserInitiated | R::ServerInitiated => true,
        R::Other(text) => [C::LogoffByUser, C::RpcInitiatedDisconnectByuser]
            .into_iter()
            .any(|c| *text == ErrorInfo::ProtocolIndependentCode(c).description()),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn active_session(
    framed: Framed,
    result: ironrdp_connector::ConnectionResult,
    channels: Channels,
    cmd_tx: mpsc::UnboundedSender<Cmd>,
    cmd_rx: &mut mpsc::UnboundedReceiver<Cmd>,
    initial_scale: u32,
    initial_viewer: Option<Viewer>,
    redirected: &mut Option<(Box<ServerRedirectionPdu>, Option<Viewer>)>,
) -> Result<String, String> {
    log::info!(
        "RDP : canal de messages (mesure du réseau par le serveur) : {}",
        result.message_channel_id.map_or("absent".to_string(), |id| id.to_string())
    );
    let (mut reader, mut writer) = split_tokio_framed(framed);
    let mut image = DecodedImage::new(PixelFormat::RgbA32, result.desktop_size.width, result.desktop_size.height);
    let activation_factory = result.activation_factory;
    let mut stage = ActiveStageBuilder {
        static_channels: result.static_channels,
        user_channel_id: result.user_channel_id,
        io_channel_id: result.io_channel_id,
        message_channel_id: result.message_channel_id,
        share_id: result.share_id,
        compression_type: result.compression_type,
        enable_server_pointer: result.enable_server_pointer,
        pointer_software_rendering: result.pointer_software_rendering,
    }
    .build();

    let mut viewer: Option<Viewer> = initial_viewer;
    let mut wire = Wire::default();
    // size last announced to the tab (the graphics pipeline resizes the image itself)
    let mut shown = (image.width(), image.height());
    let mut dirty = Dirty::default();
    // frame sent to the tab and not acknowledged yet
    let mut in_flight: Option<std::time::Instant> = None;
    let started = std::time::Instant::now();
    // diagnostics: ORBITERM_RDP_NOACK=1 sends every frame without waiting for the tab
    let paced = std::env::var_os("ORBITERM_RDP_NOACK").is_none();
    let mut flush = tokio::time::interval(Duration::from_millis(10));
    flush.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut pending_resize: Option<(u16, u16, tokio::time::Instant)> = None;
    // display scale last sent to the server (connection, then resizes)
    let mut scale = initial_scale;
    let mut last_pointer: Option<Vec<u8>> = None;
    // last network measurement of the server (message for the tab)
    let mut link: Option<Vec<u8>> = None;
    let Channels { clip: mut clip_rx, gpu: gpu_queue, drive, audio: mut audio_rx, rdpdr: mut rdpdr_rx, udp, server } = channels;
    // read by a task of its own, so its packets are always acknowledged (see crate::rdp_udp::Link)
    let mut udp = udp.map(crate::rdp_udp::Link::new);
    // the response accepting the tunnel has gone out: the server may now move channels onto it
    if udp.is_some() {
        stage.enable_reliable_udp_dvc_tunnel().map_err(|e| e.to_string())?;
    }
    let mut udp_logged = false;
    // UDP tunnel data that arrived before the Soft-Sync request (on TCP) switched channels to
    // the tunnel: the two transports race, and Windows may open a channel on the tunnel
    // first. Kept, then processed once the switch is done (it was a fatal error).
    let mut udp_early: Vec<Vec<u8>> = Vec::new();
    let mut udp_meter = crate::rdp_udp::Meter::default();
    // transport last announced to the tab
    let mut udp_shown = false;
    // clipboard: our text (CRLF, as sent to the server), last text received from the server
    let mut local_clip: Option<String> = None;
    let mut remote_clip: Option<String> = None;
    // graphics pipeline: frame acknowledgements held since (released once the tab has shown the
    // frames, so the server encodes at the pace of the display), and "the tab just drew a frame"
    let mut acks_held: Option<std::time::Instant> = None;
    let mut tab_drew = false;
    // text typed with "Coller le texte", sent a few characters per tick
    let mut typing: std::collections::VecDeque<FastPathInputEvent> = std::collections::VecDeque::new();
    // graphics pipeline composited by the tab: mode asked by the tab (and since when), frames
    // sent to it and frames it has shown
    let mut want_gpu: Option<(bool, std::time::Instant)> = None;
    // the tab composited the picture when the server closed the graphics channel
    let mut regain_gpu = false;
    let mut gpu = false;
    let mut gpu_shown: u64 = 0;
    // frames held while the tab is behind (see crate::rdp_gpu::Pacer)
    let mut pacer = crate::rdp_gpu::Pacer::default();
    // the tab decodes H.264 itself (Windows, hardware decoder), else it is decoded here
    let mut tab_dec = true;
    let mut repair = Repair::new();
    let mut force_reset = false;
    // viewer kept across a redirection: the new desktop replaces the old one
    if viewer.is_some() {
        emit(&mut viewer, Message::binary(size_message(image.width(), image.height())));
        dirty.all(image.width(), image.height());
    }

    loop {
        let replay_udp = !udp_early.is_empty() && udp_switched(&mut stage);
        let outputs = tokio::select! {
            // keyboard and mouse first: a busy server connection never delays them
            biased;
            cmd = cmd_rx.recv() => match cmd {
                None | Some(Cmd::Close) => {
                    let out = stage.graceful_shutdown().map_err(|e| e.to_string())?;
                    for o in out {
                        if let ActiveStageOutput::ResponseFrame(f) = o {
                            let _ = writer.write_all(&f).await;
                        }
                    }
                    return Ok(tr!("session RDP fermée", "RDP session closed"));
                }
                Some(Cmd::Viewer(ws)) => {
                    let (s, mut stream) = (*ws).split();
                    viewer = Some(Viewer::start(s));
                    emit(&mut viewer, Message::binary(size_message(image.width(), image.height())));
                    if let Some(p) = &last_pointer {
                        emit(&mut viewer, Message::binary(p.clone()));
                    }
                    if let Some(m) = &link {
                        emit(&mut viewer, Message::binary(m.clone()));
                    }
                    if udp_shown {
                        emit(&mut viewer, Message::text(serde_json::json!({ "t": "udp", "on": true }).to_string()));
                    }
                    in_flight = None;
                    gpu_shown = 0;
                    pacer.new_viewer();
                    dirty.all(image.width(), image.height());
                    // viewer input → this loop (through the command channel)
                    let tx = cmd_tx.clone();
                    tokio::spawn(async move {
                        while let Some(Ok(m)) = stream.next().await {
                            let Message::Text(t) = m else { continue };
                            match serde_json::from_str::<WsIn>(&t) {
                                Ok(i) => {
                                    if tx.send(Cmd::In(i)).is_err() {
                                        break;
                                    }
                                }
                                Err(e) => log::warn!("RDP : message de l'onglet ignoré ({e}) : {}", t.chars().take(120).collect::<String>()),
                            }
                        }
                    });
                    Vec::new()
                }
                Some(Cmd::In(WsIn::Ack { n })) => {
                    in_flight = None;
                    tab_drew = true;
                    pacer.shown(n.saturating_sub(gpu_shown));
                    gpu_shown = gpu_shown.max(n);
                    if !gpu && paced && !dirty.is_empty() && viewer.is_some() {
                        send_frame(&mut viewer, &image, &mut dirty, started, wire);
                        in_flight = Some(std::time::Instant::now());
                    }
                    Vec::new()
                }
                Some(Cmd::In(WsIn::Resize { w, h, s })) => {
                    // debounced: applied 400 ms after the last resize of the tab
                    let rescale = s != 0 && s != scale;
                    if rescale {
                        scale = s;
                    }
                    if w >= 200 && h >= 200 && ((w, h) != (image.width(), image.height()) || rescale) {
                        pending_resize = Some((w, h, tokio::time::Instant::now() + Duration::from_millis(400)));
                    }
                    Vec::new()
                }
                Some(Cmd::In(WsIn::Clip { s })) => {
                    // ignore the echo of what the server just gave us
                    if remote_clip.as_deref() != Some(s.as_str()) && !s.is_empty() {
                        let t = rdp_channels::to_remote(&s);
                        if local_clip.as_deref() != Some(t.as_str()) {
                            local_clip = Some(t);
                            if let Some(cliprdr) = stage.get_svc_processor_mut::<CliprdrClient>()
                                && cliprdr.is_ready()
                            {
                                let msgs = cliprdr
                                    .initiate_copy(&[ClipboardFormat::new(CF_UNICODETEXT)])
                                    .map_err(|e| e.to_string())?;
                                let frame = stage.process_svc_processor_messages(msgs).map_err(|e| e.to_string())?;
                                writer.write_all(&frame).await.map_err(|e| e.to_string())?;
                            }
                        }
                    }
                    Vec::new()
                }
                Some(Cmd::In(WsIn::Gpu { on, why, dec })) => {
                    // diagnostics: ORBITERM_RDP_TAB_H264=0/1 forces where H.264 is decoded
                    tab_dec = match std::env::var("ORBITERM_RDP_TAB_H264").as_deref() {
                        Ok("0") => false,
                        Ok("1") => true,
                        _ => dec,
                    };
                    if why.is_empty() {
                        log::info!("RDP : l'onglet demande la composition GPU : {on} (H.264 décodé par {})", if tab_dec && cfg!(windows) { "l'onglet" } else { "Orbiterm" });
                    } else {
                        log::info!("RDP : composition par l'onglet indisponible ({why})");
                    }
                    want_gpu = Some((on, std::time::Instant::now()));
                    regain_gpu = false;
                    Vec::new()
                }
                Some(Cmd::In(m @ WsIn::Text { .. })) => {
                    typing.extend(input_events(m));
                    Vec::new()
                }
                Some(Cmd::In(m)) => {
                    let events = input_events(m);
                    if events.is_empty() {
                        Vec::new()
                    } else {
                        stage.process_fastpath_input(&mut image, &events).map_err(|e| e.to_string())?
                    }
                }
            },
            a = async {
                match audio_rx.as_mut() {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                }
            } => {
                match a {
                    // no viewer: the sound is dropped (nobody to hear it)
                    Some(frame) => emit(&mut viewer, Message::binary(frame)),
                    None => audio_rx = None,
                }
                continue;
            }
            pdu = async {
                match rdpdr_rx.as_mut() {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                }
            } => {
                let Some(pdu) = pdu else {
                    rdpdr_rx = None;
                    continue;
                };
                // received on the dynamic channel: processed (and answered) by the static one
                let Some(rdpdr) = stage.get_svc_processor_mut::<Rdpdr>() else { continue };
                let msgs = ironrdp_svc::SvcProcessor::process(rdpdr, &pdu).map_err(|e| e.to_string())?;
                if !msgs.is_empty() {
                    let frame = stage.process_svc_messages_by_name(&Rdpdr::NAME, msgs).map_err(|e| e.to_string())?;
                    writer.write_all(&frame).await.map_err(|e| e.to_string())?;
                }
                Vec::new()
            }
            ev = async {
                match clip_rx.as_mut() {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                }
            } => {
                let Some(ev) = ev else {
                    clip_rx = None;
                    continue;
                };
                let Some(cliprdr) = stage.get_svc_processor_mut::<CliprdrClient>() else { continue };
                let msgs = match ev {
                    // received on the dynamic channel: processed (and answered) by the static one
                    ClipEvent::FromDvc(pdu) => Some(ironrdp_svc::SvcProcessor::process(cliprdr, &pdu).map(Into::into)),
                    ClipEvent::AdvertiseLocal => {
                        let formats: Vec<ClipboardFormat> =
                            local_clip.iter().map(|_| ClipboardFormat::new(CF_UNICODETEXT)).collect();
                        Some(cliprdr.initiate_copy(&formats))
                    }
                    ClipEvent::RemoteCopy(true) => Some(cliprdr.initiate_paste(CF_UNICODETEXT)),
                    ClipEvent::RemoteCopy(false) => None,
                    ClipEvent::DataRequest(format) => {
                        let resp = match (&local_clip, format == CF_UNICODETEXT) {
                            (Some(t), true) => FormatDataResponse::new_unicode_string(t),
                            _ => FormatDataResponse::new_error(),
                        };
                        Some(cliprdr.submit_format_data(resp))
                    }
                    ClipEvent::DataResponse(text) => {
                        if let Some(t) = text
                            && !t.is_empty()
                        {
                            let m = serde_json::json!({ "t": "clip", "s": t }).to_string();
                            remote_clip = Some(t);
                            emit(&mut viewer, Message::text(m));
                        }
                        None
                    }
                };
                if let Some(msgs) = msgs {
                    let msgs = msgs.map_err(|e| e.to_string())?;
                    let frame = stage.process_svc_processor_messages(msgs).map_err(|e| e.to_string())?;
                    writer.write_all(&frame).await.map_err(|e| e.to_string())?;
                }
                Vec::new()
            }
            frame = reader.read_pdu() => {
                let (action, payload) = match frame {
                    Ok(f) => f,
                    // the server closed the connection cleanly (xrdp logoff, …)
                    Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                        let on_udp = udp.is_some() && stage.reliable_udp_dvc_tunnel_in_use();
                        if on_udp {
                            crate::rdp_udp::failed(&server);
                        }
                        return closed_by_server(on_udp);
                    }
                    Err(e) => return Err(e.to_string()),
                };
                wire.bytes += payload.len() as u64;
                // arrival time: the server's bandwidth measurements are timed with it
                let out = match stage.process(&mut image, action, &payload, reader.last_read_at()) {
                    Ok(o) => o,
                    Err(e) => {
                        // a redirection IronRDP cannot read (GNOME Remote Desktop) is read here
                        let lenient = (action == ironrdp_pdu::Action::X224)
                            .then(|| ironrdp_pdu::mcs::decode_send_data_indication(&payload).ok())
                            .flatten()
                            .and_then(|ind| crate::rdstls::lenient_redirection(ind.user_data));
                        if let Some(r) = lenient.filter(|r| !r.is_informational()) {
                            log::info!("RDP : redirection demandée par le serveur (lue malgré « {e} ») : {r:?}");
                            *redirected = Some((Box::new(r), viewer.take()));
                            return Ok(String::new());
                        }
                        // data on a dynamic channel this client refused or never opened: GNOME
                        // Remote Desktop sends its audio formats on AUDIO_PLAYBACK_DVC even after
                        // the creation was declined; mstsc ignores it, so do we
                        if format!("{e:?}").contains("non existing DVC channel") {
                            log::debug!("RDP : données ignorées sur un canal dynamique non ouvert ({} octets)", payload.len());
                            Vec::new()
                        } else {
                            log::debug!("RDP : PDU {action:?} illisible ({} octets) : {e:?}\n{}", payload.len(), hex_dump(&payload, 2048));
                            return Err(e.to_string());
                        }
                    }
                };
                if (image.width(), image.height()) != shown {
                    shown = (image.width(), image.height());
                    wire.mode = picture_mode(&stage);
                    emit(&mut viewer, Message::binary(size_message(shown.0, shown.1)));
                    in_flight = None;
                    dirty.all(shown.0, shown.1);
                }
                if wire.mode == 0 && wire.bytes < 4 << 20 {
                    wire.mode = picture_mode(&stage);
                }
                out
            }
            m = async {
                if replay_udp {
                    // nothing new: wakes the branch below to process the early data
                    return Some(ironrdp_rdpeudp_tokio::TunnelMessage { sub_headers: Vec::new(), data: Vec::new() });
                }
                match udp.as_mut() {
                    Some(t) => t.recv_message().await,
                    None => std::future::pending().await,
                }
            } => {
                let Some(m) = m else {
                    // the tunnel closed: channels moved onto it are lost (the tab reconnects);
                    // before Soft-Sync, the session just goes on over TCP
                    if stage.reliable_udp_dvc_tunnel_in_use() {
                        crate::rdp_udp::failed(&server);
                        return Err(crate::rdp_udp::lost());
                    }
                    log::info!("RDP : transport UDP fermé avant usage, la session reste en TCP");
                    udp = None;
                    let _ = stage.disable_reliable_udp_dvc_tunnel();
                    continue;
                };
                if !udp_logged {
                    udp_logged = true;
                    log::info!("RDP : premières données reçues par le transport UDP");
                }
                // network measurements of the server, in the message's sub-headers
                let (replies, measured) = udp_meter.on_message(&m);
                if !replies.is_empty()
                    && let Some(t) = &udp
                {
                    let reply = ironrdp_rdpeudp_tokio::TunnelMessage { sub_headers: replies, data: Vec::new() };
                    t.send_message(reply).await.map_err(|e| tr!("transport UDP : {e}", "UDP transport: {e}"))?;
                }
                if let Some((rtt, kbps)) = measured {
                    link = Some(link_message(rtt, kbps));
                    if let Some(l) = &link {
                        emit(&mut viewer, Message::binary(l.clone()));
                    }
                }
                let switched = udp_switched(&mut stage);
                let mut queue = if switched { std::mem::take(&mut udp_early) } else { Vec::new() };
                if !m.data.is_empty() {
                    if switched {
                        queue.push(m.data);
                    } else if udp_early.len() < 1024 {
                        log::debug!("RDP : données UDP reçues avant le basculement Soft-Sync, mises de côté");
                        udp_early.push(m.data);
                    } else {
                        return Err(tr!("transport UDP : trop de données avant le basculement Soft-Sync", "UDP transport: too much data before the Soft-Sync switch"));
                    }
                }
                let mut outs = Vec::new();
                for data in queue {
                wire.bytes += data.len() as u64;
                let (batch, out) = stage
                    .process_dvc_tunnel(&mut image, ironrdp_dvc::pdu::SoftSyncTunnelType::RELIABLE_UDP, &data)
                    .map_err(|e| {
                        let head: Vec<String> = data.iter().take(48).map(|b| format!("{b:02x}")).collect();
                        log::warn!("RDP : message UDP illisible ({} octets : {}) : {e:#?}", data.len(), head.join(" "));
                        e.to_string()
                    })?;
                let id = batch.channel_id();
                let replies = crate::rdp_udp::route(&mut stage, id, batch.into_messages())?;
                send_out(replies, &mut writer, udp.as_ref()).await?;
                if (image.width(), image.height()) != shown {
                    shown = (image.width(), image.height());
                    wire.mode = picture_mode(&stage);
                    emit(&mut viewer, Message::binary(size_message(shown.0, shown.1)));
                    in_flight = None;
                    dirty.all(shown.0, shown.1);
                }
                if wire.mode == 0 && wire.bytes < 4 << 20 {
                    wire.mode = picture_mode(&stage);
                }
                outs.extend(out);
                }
                outs
            }
            _ = flush.tick() => {
                if !typing.is_empty() {
                    let n = typing.len().min(TYPING_EVENTS_PER_TICK);
                    let chunk: Vec<FastPathInputEvent> = typing.drain(..n).collect();
                    for o in stage.process_fastpath_input(&mut image, &chunk).map_err(|e| e.to_string())? {
                        if let ActiveStageOutput::ResponseFrame(f) = o {
                            writer.write_all(&f).await.map_err(|e| e.to_string())?;
                        }
                    }
                }
                // shared folder: I/O completed by the backend's worker threads
                if drive
                    && let Some(rdpdr) = stage.get_svc_processor_mut::<Rdpdr>()
                {
                    let msgs = rdpdr.poll_deferred_messages().map_err(|e| e.to_string())?;
                    if !msgs.is_empty() {
                        let frame = stage.process_svc_messages_by_name(&Rdpdr::NAME, msgs).map_err(|e| e.to_string())?;
                        writer.write_all(&frame).await.map_err(|e| e.to_string())?;
                    }
                }
                if let Some((w, h, at)) = pending_resize
                    && at <= tokio::time::Instant::now()
                {
                    pending_resize = None;
                    let (w, h) = MonitorLayoutEntry::adjust_display_size(u32::from(w), u32::from(h));
                    let (sf, dims) = match scale_factor(scale) {
                        Some(sf) => (Some(sf), Some(physical_mm(w as u16, h as u16, sf))),
                        None => (Some(100), None),
                    };
                    match stage.prepare_resize(w, h, sf, dims) {
                        Some(Ok(batch)) => {
                            let id = batch.channel_id();
                            let out = crate::rdp_udp::route(&mut stage, id, batch.into_messages())?;
                            send_out(out, &mut writer, udp.as_ref()).await?;
                            Vec::new()
                        }
                        Some(Err(e)) => return Err(e.to_string()),
                        None => Vec::new(), // server without dynamic resolution: keep the size, the tab scales
                    }
                } else {
                    // without a viewer the changes keep accumulating (as one area at most)
                    // an acknowledgement lost with a stalled tab: go on once its queue is empty
                    let free = match in_flight {
                        None => true,
                        Some(t) => !paced || (t.elapsed() > Duration::from_millis(500) && viewer.as_ref().is_some_and(Viewer::idle)),
                    };
                    if free && !dirty.is_empty() && viewer.is_some() {
                        send_frame(&mut viewer, &image, &mut dirty, started, wire);
                        in_flight = Some(std::time::Instant::now());
                    }
                    Vec::new()
                }
            }
        };

        for out in outputs {
            match out {
                ActiveStageOutput::ResponseFrame(f) => writer.write_all(&f).await.map_err(|e| e.to_string())?,
                ActiveStageOutput::GraphicsUpdate(r) => {
                    if !gpu {
                        dirty.add(&r);
                    }
                }
                ActiveStageOutput::PointerDefault => {
                    last_pointer = Some(vec![4]);
                    emit(&mut viewer, Message::binary(vec![4u8]));
                }
                ActiveStageOutput::PointerHidden => {
                    last_pointer = Some(vec![5]);
                    emit(&mut viewer, Message::binary(vec![5u8]));
                }
                ActiveStageOutput::PointerPosition { .. } => {}
                ActiveStageOutput::AutoDetect(ironrdp_pdu::rdp::autodetect::AutoDetectRequest::NetworkCharacteristicsResult {
                    bandwidth_kbps,
                    average_rtt_ms,
                    ..
                }) => {
                    // the link as the server measured it: shown in the statistics
                    link = Some(link_message(average_rtt_ms, bandwidth_kbps.unwrap_or(0)));
                    if let Some(m) = &link {
                        emit(&mut viewer, Message::binary(m.clone()));
                    }
                }
                ActiveStageOutput::AutoDetect(other) => log::debug!("RDP : mesure réseau {other:?}"),
                ActiveStageOutput::PointerBitmap(p) => {
                    let mut m = vec![3u8];
                    for v in [p.hotspot_x, p.hotspot_y, p.width, p.height] {
                        m.extend_from_slice(&v.to_le_bytes());
                    }
                    m.extend_from_slice(&p.bitmap_data);
                    last_pointer = Some(m.clone());
                    emit(&mut viewer, Message::binary(m));
                }
                ActiveStageOutput::DeactivateAll => {
                    // Deactivation-Reactivation Sequence (e.g. after a resolution change)
                    let mut activation = activation_factory.create();
                    let mut buf = WriteBuf::new();
                    let mut skipped = 0u32;
                    let mut deferred = Vec::new();
                    loop {
                        let written =
                            match reactivation_step(&mut reader, &mut activation, &mut buf, &mut skipped, &mut deferred).await? {
                                Ok(w) => w,
                                Err(end) => return Ok(end),
                            };
                        if written.size().is_some() {
                            writer.write_all(buf.filled()).await.map_err(|e| e.to_string())?;
                        }
                        if let ConnectionActivationState::Finalized {
                            desktop_size,
                            share_id,
                            enable_server_pointer,
                            pointer_software_rendering,
                            ..
                        } = activation.connection_activation_state()
                        {
                            image = DecodedImage::new(PixelFormat::RgbA32, desktop_size.width, desktop_size.height);
                            stage.set_fastpath_processor(
                                fast_path::ProcessorBuilder {
                                    io_channel_id: activation.io_channel_id(),
                                    user_channel_id: activation.user_channel_id(),
                                    share_id,
                                    enable_server_pointer,
                                    pointer_software_rendering,
                                }
                                .build(),
                            );
                            stage.set_share_id(share_id);
                            stage.set_enable_server_pointer(enable_server_pointer);
                            emit(&mut viewer, Message::binary(size_message(desktop_size.width, desktop_size.height)));
                            shown = (desktop_size.width, desktop_size.height);
                            dirty.clear();
                            break;
                        }
                    }
                    for pdu in deferred {
                        let outs = stage.process(&mut image, ironrdp_pdu::Action::X224, &pdu, None).map_err(|e| e.to_string())?;
                        for o in outs {
                            if let ActiveStageOutput::ResponseFrame(f) = o {
                                writer.write_all(&f).await.map_err(|e| e.to_string())?;
                            }
                        }
                    }
                }
                ActiveStageOutput::ServerRedirection(r) => {
                    log::info!("RDP : redirection demandée par le serveur : {r:?}");
                    // LB_NOREDIRECT: informational only
                    if !r.is_informational() {
                        // the tab stays open: the connection to the target takes over the viewer
                        *redirected = Some((r, viewer.take()));
                        return Ok(String::new());
                    }
                }
                ActiveStageOutput::Terminate(reason) => {
                    let text = tr!("session RDP terminée : {reason}", "RDP session ended: {reason}");
                    return Ok(if user_ended(&reason) { ended(text) } else { text });
                }
                _ => {}
            }
        }

        // the server reopened the graphics channel (xrdp does on every resize): the new client
        // composes the picture here; the tab gets it back once the channel is ready
        if gpu && want_gpu.is_none() && !gpu_on(&stage) {
            log::info!("RDP : canal graphique fermé par le serveur");
            gpu = false;
            if let Some(q) = &gpu_queue
                && let Ok(mut q) = q.lock()
            {
                q.on = false;
                q.clear();
            }
            (gpu_shown, acks_held, in_flight) = (0, None, None);
            pacer.clear();
            emit(&mut viewer, Message::text(serde_json::json!({ "t": "g", "on": false }).to_string()));
            dirty.all(image.width(), image.height());
            regain_gpu = true;
        }
        // asked once the new channel exists (asked before, the switch would find no channel and
        // answer "off" at once)
        if regain_gpu && stage.get_dvc::<GraphicsPipelineClient>().is_some() {
            log::info!("RDP : canal graphique rouvert par le serveur");
            regain_gpu = false;
            want_gpu = Some((true, std::time::Instant::now()));
        }

        let dropped = stage.get_dvc::<GraphicsPipelineClient>().map_or(0, |g| g.processor().dropped_updates());
        if want_gpu.is_none() && repair.due(dropped, std::time::Instant::now()) {
            log::warn!("RDP : {dropped} mise(s) à jour d'image perdue(s), image complète redemandée");
            want_gpu = Some((gpu, std::time::Instant::now()));
            force_reset = true;
        }

        // graphics pipeline composited by the tab: switch asked by the tab, once the channel is ready
        if let Some((on, since)) = want_gpu {
            let on = on && gpu_queue.is_some();
            let answer = match gpu_switch(&mut stage, on, force_reset, tab_dec) {
                Ok(Some((f, switched))) => {
                    send_out(f, &mut writer, udp.as_ref()).await?;
                    Some(if switched { on } else { gpu_on(&stage) })
                }
                Ok(None) => Some(gpu_on(&stage)),
                // channel not ready yet (connection, reset in progress): asked again later
                Err(()) if since.elapsed() < Duration::from_secs(10) => None,
                Err(()) => Some(gpu_on(&stage)),
            };
            if let Some(now_on) = answer {
                want_gpu = None;
                force_reset = false;
                gpu = now_on;
                if let Some(q) = &gpu_queue
                    && let Ok(mut q) = q.lock()
                {
                    q.on = now_on;
                    q.clear();
                }
                gpu_shown = 0;
                pacer.clear();
                acks_held = None;
                log::info!("RDP : image composée par {}", if now_on { "l'onglet (GPU)" } else { "le moteur" });
                emit(&mut viewer, Message::text(serde_json::json!({ "t": "g", "on": now_on }).to_string()));
                if !now_on {
                    in_flight = None;
                    dirty.all(image.width(), image.height());
                }
            }
        }
        if gpu && let Some(q) = &gpu_queue {
            let (msgs, overflow) = match q.lock() {
                Ok(mut q) => {
                    let overflow = std::mem::take(&mut q.overflow);
                    (q.take(), overflow)
                }
                Err(_) => (Vec::new(), false),
            };
            for m in msgs {
                pacer.push(m);
            }
            // the commands of the frames go in one message (a WebSocket message costs far more
            // than its bytes to the tab), closed by the frame marker; held while the tab is behind
            let limit = if viewer.is_some() && paced { crate::rdp_gpu::Pacer::limit() } else { None };
            if let Some((frame, _)) = pacer.take(limit) {
                let mut batch = crate::rdp_gpu::Batch::default();
                for m in &frame {
                    batch.push(m);
                }
                if let Some(b) = batch.take() {
                    emit(&mut viewer, Message::binary(b));
                }
                let mut end = vec![8u8];
                end.extend_from_slice(&(started.elapsed().as_millis() as u32).to_le_bytes());
                end.extend_from_slice(&((wire.bytes / 1024) as u32).to_le_bytes());
                end.push(wire.mode);
                emit(&mut viewer, Message::binary(end));
            }
            if overflow {
                // the tab no longer reads: the whole desktop again once it does
                want_gpu = Some((true, std::time::Instant::now()));
            }
        }

        // Frame acknowledgements (graphics pipeline): sent once the tab has drawn the frames, or
        // right away when nothing waits to be drawn (no tab, nothing changed on screen), so the
        // server never encodes pictures faster than they are shown (the Windows client delays
        // its acknowledgements the same way). Composited by the tab, the frames it has not shown
        // yet stay unacknowledged.
        if stage.get_dvc::<GraphicsPipelineClient>().is_some_and(|g| g.processor().held_frame_acks() > 0) {
            let idle = !gpu && in_flight.is_none() && dirty.is_empty();
            let late = acks_held.is_some_and(|t| t.elapsed() > if gpu { GPU_ACK_HOLD_MAX } else { ACK_HOLD_MAX });
            if viewer.is_none() || !paced || tab_drew || idle || late {
                let keep = if gpu && viewer.is_some() && paced && !late {
                    pacer.unshown()
                } else {
                    0
                };
                let f = take_frame_acks(&mut stage, keep)?;
                send_out(f, &mut writer, udp.as_ref()).await?;
                acks_held = None;
            } else if acks_held.is_none() {
                acks_held = Some(std::time::Instant::now());
            }
        }
        tab_drew = false;

        // the server moved the channels onto the UDP tunnel (Soft-Sync): shown in the statistics
        let on_udp = udp.is_some() && stage.reliable_udp_dvc_tunnel_in_use();
        if on_udp != udp_shown {
            udp_shown = on_udp;
            log::info!("RDP : image transportée par {}", if on_udp { "UDP" } else { "TCP" });
            emit(&mut viewer, Message::text(serde_json::json!({ "t": "udp", "on": on_udp }).to_string()));
        }
    }
}

