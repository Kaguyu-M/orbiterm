//! RDP static virtual channels of the embedded client: shared clipboard (CLIPRDR, text)
//! and local folder sharing (RDPDR drive redirection).
//!
//! The clipboard backend does no I/O itself: IronRDP calls it synchronously while processing
//! PDUs; it only forwards the events to the session loop, which answers through the
//! `Cliprdr` processor and talks to the tab (the tab owns the local clipboard).

use std::path::Path;

use ironrdp_cliprdr::backend::CliprdrBackend;
use ironrdp_cliprdr::pdu::{
    ClipboardFormat, ClipboardFormatId, ClipboardGeneralCapabilityFlags, FileContentsRequest, FileContentsResponse,
    FormatDataRequest, FormatDataResponse, LockDataId,
};
use ironrdp_cliprdr::{Cliprdr, CliprdrClient};
use ironrdp_dvc::{DvcClientProcessor, DvcMessage, DvcProcessor};
use ironrdp_pdu::PduResult;
use ironrdp_rdpdr::Rdpdr;
use ironrdp_rdpdr::backend::{RdpdrBackend, RdpdrBackendFactory as _};
use ironrdp_rdpdr::pdu::efs::{
    AnyIoCtlCode, DecodedDeviceControlRequest, DeviceControlRequest, DeviceIoRequest, FileInformationClass,
    PrinterIoRequest, ServerDeviceAnnounceResponse, ServerDriveIoRequest,
};
use ironrdp_rdpdr::pdu::esc::{ScardCall, ScardIoCtlCode};
use ironrdp_rdpdr::pdu::esp::PortIoRequest;
use ironrdp_svc::SvcMessage;
use tokio::sync::mpsc;

pub const CF_UNICODETEXT: ClipboardFormatId = ClipboardFormatId::CF_UNICODETEXT;
/// Biggest clipboard text exchanged (characters), to keep the bridge responsive.
pub const MAX_CLIP_CHARS: usize = 4 * 1024 * 1024;

/// Clipboard events raised by IronRDP, handled by the session loop.
#[derive(Debug)]
pub enum ClipEvent {
    /// the server is ready: advertise our clipboard
    AdvertiseLocal,
    /// the remote clipboard changed; `true` when it holds text
    RemoteCopy(bool),
    /// the server pastes: it wants our text
    DataRequest(ClipboardFormatId),
    /// text received from the server (`None`: error / not text)
    DataResponse(Option<String>),
    /// a CLIPRDR PDU the server sent on the dynamic "cliprdr" channel (see [ClipDvc])
    FromDvc(Vec<u8>),
}

#[derive(Debug)]
pub struct ClipBackend {
    tx: mpsc::UnboundedSender<ClipEvent>,
    tmp: String,
}

ironrdp_core::impl_as_any!(ClipBackend);

impl CliprdrBackend for ClipBackend {
    fn temporary_directory(&self) -> &str {
        &self.tmp
    }

    fn client_capabilities(&self) -> ClipboardGeneralCapabilityFlags {
        // text only: no file transfer through the clipboard
        ClipboardGeneralCapabilityFlags::USE_LONG_FORMAT_NAMES
    }

    fn on_ready(&mut self) {}

    fn on_request_format_list(&mut self) {
        let _ = self.tx.send(ClipEvent::AdvertiseLocal);
    }

    fn on_process_negotiated_capabilities(&mut self, _capabilities: ClipboardGeneralCapabilityFlags) {}

    fn on_remote_copy(&mut self, available_formats: &[ClipboardFormat]) {
        let text = available_formats.iter().any(|f| f.id() == CF_UNICODETEXT);
        let _ = self.tx.send(ClipEvent::RemoteCopy(text));
    }

    fn on_format_data_request(&mut self, request: FormatDataRequest) {
        let _ = self.tx.send(ClipEvent::DataRequest(request.format));
    }

    fn on_format_data_response(&mut self, response: FormatDataResponse<'_>) {
        let text = if response.is_error() { None } else { response.to_unicode_string().ok() };
        let _ = self.tx.send(ClipEvent::DataResponse(text.map(|t| normalize_remote(&t))));
    }

    fn on_file_contents_request(&mut self, _request: FileContentsRequest) {}

    fn on_file_contents_response(&mut self, _response: FileContentsResponse<'_>) {}

    fn on_lock(&mut self, _data_id: LockDataId) {}

    fn on_unlock(&mut self, _data_id: LockDataId) {}
}

/// Clipboard channels + the receiver of their events: the static CLIPRDR channel, and the
/// dynamic "cliprdr" channel Windows opens when the session uses the UDP transport.
pub fn clipboard() -> (CliprdrClient, ClipDvc, mpsc::UnboundedReceiver<ClipEvent>) {
    let (tx, rx) = mpsc::unbounded_channel();
    let tmp = std::env::temp_dir().to_string_lossy().into_owned();
    let dvc = ClipDvc { tx: tx.clone() };
    (Cliprdr::new(Box::new(ClipBackend { tx, tmp })), dvc, rx)
}

/// Dynamic "cliprdr" channel. With the UDP transport, Windows sends its clipboard PDUs on this
/// channel instead of the static one, but still only listens on the static channel (answers
/// sent on the dynamic channel are ignored), and refusing the dynamic channel leaves the
/// clipboard dead. Its PDUs are therefore handed to the static channel's processor (session
/// loop), which answers on the static channel as usual.
#[derive(Debug)]
pub struct ClipDvc {
    tx: mpsc::UnboundedSender<ClipEvent>,
}

ironrdp_core::impl_as_any!(ClipDvc);

impl DvcProcessor for ClipDvc {
    fn channel_name(&self) -> &str {
        "cliprdr"
    }

    fn start(&mut self, _channel_id: u32) -> PduResult<Vec<DvcMessage>> {
        Ok(Vec::new())
    }

    fn process(&mut self, _channel_id: u32, payload: &[u8]) -> PduResult<Vec<DvcMessage>> {
        let _ = self.tx.send(ClipEvent::FromDvc(payload.to_vec()));
        Ok(Vec::new())
    }
}

impl DvcClientProcessor for ClipDvc {}

/// Remote (Windows) text → local: CRLF to LF on Linux, trailing NULs removed.
fn normalize_remote(t: &str) -> String {
    let t = t.trim_end_matches('\0');
    let t: String = t.chars().take(MAX_CLIP_CHARS).collect();
    if cfg!(windows) { t } else { t.replace("\r\n", "\n") }
}

/// Local text → remote: Windows expects CRLF line ends.
pub fn to_remote(t: &str) -> String {
    let t: String = t.chars().take(MAX_CLIP_CHARS).collect();
    t.replace("\r\n", "\n").replace('\n', "\r\n")
}

// ---------------------------------------------------------------- folder sharing

/// RDPDR device ID of the shared folder (any non-zero ID outside the drive letters works).
const SHARE_DEVICE_ID: u32 = 0x100;

/// Name shown on the remote side ("<name> on <computer>"): letters, digits, `-` and `_`.
pub fn share_name(dir: &Path) -> String {
    let base = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let name: String = base
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .take(7)
        .collect();
    if name.trim_matches('_').is_empty() { "Orbiterm".into() } else { name }
}

/// Device redirection channel with no device: Windows only redirects the sound (RDPSND)
/// of a client that also has RDPDR (FreeRDP opens it with the sound for the same reason).
pub fn empty_device_channel() -> Rdpdr {
    Rdpdr::new(Box::new(ironrdp_rdpdr::NoopRdpdrBackend), hostname())
}

/// Device redirection over UDP: as with the clipboard, Windows opens a dynamic channel named
/// "rdpdr" instead of using the static one; its PDUs are handed to the static channel's
/// processor (session loop), which answers on the static channel. Without it Windows never
/// starts the device redirection, and with it the sound.
#[derive(Debug)]
pub struct RdpdrDvc {
    tx: mpsc::UnboundedSender<Vec<u8>>,
}

ironrdp_core::impl_as_any!(RdpdrDvc);

impl DvcProcessor for RdpdrDvc {
    fn channel_name(&self) -> &str {
        "rdpdr"
    }

    fn start(&mut self, _channel_id: u32) -> PduResult<Vec<DvcMessage>> {
        Ok(Vec::new())
    }

    fn process(&mut self, _channel_id: u32, payload: &[u8]) -> PduResult<Vec<DvcMessage>> {
        let _ = self.tx.send(payload.to_vec());
        Ok(Vec::new())
    }
}

impl DvcClientProcessor for RdpdrDvc {}

pub fn rdpdr_dvc() -> (RdpdrDvc, mpsc::UnboundedReceiver<Vec<u8>>) {
    let (tx, rx) = mpsc::unbounded_channel();
    (RdpdrDvc { tx }, rx)
}

/// RDPDR channel sharing `dir` (read/write) with the remote computer.
pub fn drive_channel(dir: &Path) -> Result<Rdpdr, String> {
    let dir = dir.canonicalize().map_err(|e| format!("{} : {e}", dir.display()))?;
    if !dir.is_dir() {
        return Err(tr!("{} n'est pas un dossier", "{} is not a folder", dir.display()));
    }
    let name = share_name(&dir);
    let computer = hostname();

    #[cfg(windows)]
    let factory = {
        use ironrdp_rdpdr_native::{RedirectedDrive, WindowsRdpdrBackendFactory};
        // canonicalize() gives a verbatim path (\\?\C:\…): the backend wants C:\…
        let plain = dir.to_string_lossy().trim_start_matches(r"\\?\").to_string();
        let drive = RedirectedDrive::new(SHARE_DEVICE_ID, name.clone(), plain, false).map_err(|e| e.to_string())?;
        WindowsRdpdrBackendFactory::new(drive)
    };
    #[cfg(not(windows))]
    let factory = ironrdp_rdpdr_native::backend::NixRdpdrBackendFactory::new(dir.to_string_lossy().into_owned())
        .with_drive(SHARE_DEVICE_ID, name.clone());

    let product = factory.build_rdpdr_backend().map_err(|e| e.to_string())?;
    let (backend, drives) = product.into_parts();
    let drives = drives.into_iter().map(|d| d.into_parts()).collect();
    Ok(Rdpdr::new(Box::new(SlashFix(backend)), computer).with_drives(Some(drives)))
}

/// xrdp sends some paths with "/" separators ("/file.txt") where RDPDR uses "\": the native
/// backend would reject them as rooted. "/" cannot appear in a file name, so it is rewritten
/// before the request reaches the backend.
#[derive(Debug)]
struct SlashFix(Box<dyn RdpdrBackend>);

ironrdp_core::impl_as_any!(SlashFix);

fn fix_path(p: &mut String) {
    if p.contains('/') {
        *p = p.replace('/', "\\");
    }
}

impl RdpdrBackend for SlashFix {
    fn supports_drive_security(&self) -> bool {
        self.0.supports_drive_security()
    }
    fn reset(&mut self) -> PduResult<()> {
        self.0.reset()
    }
    fn restore_drive(&mut self, device_id: u32) -> PduResult<()> {
        self.0.restore_drive(device_id)
    }
    fn add_drive(&mut self, device_id: u32) -> PduResult<()> {
        self.0.add_drive(device_id)
    }
    fn remove_drive(&mut self, device_id: u32) -> PduResult<Vec<SvcMessage>> {
        self.0.remove_drive(device_id)
    }
    fn handle_server_device_announce_response(&mut self, pdu: ServerDeviceAnnounceResponse) -> PduResult<()> {
        self.0.handle_server_device_announce_response(pdu)
    }
    fn handle_scard_call(
        &mut self,
        req: DeviceControlRequest<ScardIoCtlCode>,
        call: ScardCall,
    ) -> PduResult<Vec<SvcMessage>> {
        self.0.handle_scard_call(req, call)
    }
    fn handle_drive_io_request(&mut self, mut req: ServerDriveIoRequest) -> PduResult<Vec<SvcMessage>> {
        match &mut req {
            ServerDriveIoRequest::ServerCreateDriveRequest(r) => fix_path(&mut r.path),
            ServerDriveIoRequest::ServerDriveQueryDirectoryRequest(r) => fix_path(&mut r.path),
            ServerDriveIoRequest::ServerDriveSetInformationRequest(r) => {
                if let FileInformationClass::Rename(i) = &mut r.set_buffer {
                    fix_path(&mut i.file_name);
                }
            }
            _ => {}
        }
        self.0.handle_drive_io_request(req)
    }
    fn handle_drive_device_control(
        &mut self,
        req: DecodedDeviceControlRequest<AnyIoCtlCode>,
    ) -> PduResult<Vec<SvcMessage>> {
        self.0.handle_drive_device_control(req)
    }
    fn poll_deferred_messages(&mut self) -> PduResult<Vec<SvcMessage>> {
        self.0.poll_deferred_messages()
    }
    fn handle_user_logged_on(&mut self, rdpdr: &mut Rdpdr) -> PduResult<Vec<SvcMessage>> {
        self.0.handle_user_logged_on(rdpdr)
    }
    fn handle_printer_io_request(&mut self, req: PrinterIoRequest) -> PduResult<Vec<SvcMessage>> {
        self.0.handle_printer_io_request(req)
    }
    fn handle_port_io_request(&mut self, req: PortIoRequest) -> PduResult<Vec<SvcMessage>> {
        self.0.handle_port_io_request(req)
    }
    fn reject_printer_write(&mut self, req: DeviceIoRequest) -> PduResult<Vec<SvcMessage>> {
        self.0.reject_printer_write(req)
    }
}

fn hostname() -> String {
    let h = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .unwrap_or_default();
    let h = h.trim();
    if h.is_empty() { "orbiterm".into() } else { h.chars().take(15).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows over UDP: RDPDR comes on a dynamic channel named "rdpdr", handed as is to the
    /// static channel's processor; nothing is answered on the dynamic channel.
    #[test]
    fn dynamic_rdpdr_channel_forwards_to_static() {
        use ironrdp_dvc::DvcProcessor;
        let (mut dvc, mut rx) = rdpdr_dvc();
        assert_eq!(dvc.channel_name(), "rdpdr");
        assert!(dvc.start(14).unwrap().is_empty());
        // Server Announce Request (component "rD", packet "nI", version 1.13, client id 3)
        let pdu = [0x72, 0x44, 0x6e, 0x49, 0x01, 0x00, 0x0d, 0x00, 0x03, 0x00, 0x00, 0x00];
        assert!(dvc.process(14, &pdu).unwrap().is_empty());
        assert_eq!(rx.try_recv().unwrap(), pdu);
        // and the static processor understands it
        let mut rdpdr = empty_device_channel();
        assert!(!ironrdp_svc::SvcProcessor::process(&mut rdpdr, &pdu).unwrap().is_empty());
    }

    /// GNOME Remote Desktop: formats then a 1024-byte training on AUDIO_PLAYBACK_DVC; the
    /// confirm must echo the whole PDU size or the server drops the channel.
    #[test]
    fn dynamic_audio_channel_confirms_gnome_training() {
        use ironrdp_dvc::DvcProcessor;
        use ironrdp_rdpsnd::pdu::{ServerAudioFormatPdu, ServerAudioOutputPdu, TrainingPdu, Version};
        let (_static, mut dvc, _rx) = audio();
        assert_eq!(dvc.channel_name(), "AUDIO_PLAYBACK_DVC");
        dvc.start(5).unwrap();
        let formats = ServerAudioOutputPdu::AudioFormat(ServerAudioFormatPdu { version: Version::V8, formats: vec![pcm(44_100, 2)] });
        let replies = dvc.process(5, &ironrdp_core::encode_vec(&formats).unwrap()).unwrap();
        assert!(!replies.is_empty(), "client formats expected");
        // GNOME: 1024-byte Training PDU = SNDPROLOG (4) + wTimeStamp + wPackSize (4) + 1016 bytes of data
        let training = ServerAudioOutputPdu::Training(TrainingPdu { timestamp: 0, data: vec![0; 1016] });
        let bytes = ironrdp_core::encode_vec(&training).unwrap();
        assert_eq!(bytes.len(), 1024);
        let replies = dvc.process(5, &bytes).unwrap();
        assert_eq!(replies.len(), 1);
        let confirm = ironrdp_core::encode_vec(replies[0].as_ref()).unwrap();
        // SNDPROLOG (msgType 6 = training) + wTimeStamp + wPackSize
        assert_eq!(confirm[0], 6);
        assert_eq!(u16::from_le_bytes([confirm[6], confirm[7]]), 1024, "{confirm:?}");
    }

    /// Windows over UDP: the PDUs of the dynamic channel reach the static channel's processor.
    #[test]
    fn dynamic_clipboard_channel_feeds_the_static_one() {
        use ironrdp_svc::SvcProcessor as _;
        let (mut cliprdr, mut dvc, mut rx) = clipboard();
        assert_eq!(dvc.channel_name(), "cliprdr");
        // capabilities, then Monitor Ready, as captured from Windows 11
        let caps = [7, 0, 0, 0, 16, 0, 0, 0, 1, 0, 0, 0, 1, 0, 12, 0, 2, 0, 0, 0, 0x3e, 0, 0, 0];
        let ready = [1, 0, 0, 0, 0, 0, 0, 0];
        for pdu in [&caps[..], &ready[..]] {
            assert!(dvc.process(13, pdu).unwrap().is_empty());
            let Ok(ClipEvent::FromDvc(p)) = rx.try_recv() else { panic!("PDU not forwarded") };
            cliprdr.process(&p).unwrap();
        }
        // the static channel now asks for our format list (answered on the static channel)
        assert!(matches!(rx.try_recv(), Ok(ClipEvent::AdvertiseLocal)));
    }

    #[test]
    fn names_and_line_ends() {
        assert_eq!(share_name(Path::new("/home/u/Mes Documents")), "Mes_Doc");
        assert_eq!(share_name(Path::new("/")), "Orbiterm");
        assert_eq!(to_remote("a\nb\r\nc"), "a\r\nb\r\nc");
        let back = normalize_remote("a\r\nb\0");
        assert_eq!(back, if cfg!(windows) { "a\r\nb" } else { "a\nb" });
        let mut p = String::from("/dir/f.txt");
        fix_path(&mut p);
        assert_eq!(p, r"\dir\f.txt");
    }

    #[test]
    fn drive_channel_builds() {
        let dir = tempfile::tempdir().unwrap();
        let ch = drive_channel(dir.path());
        assert!(ch.is_ok(), "{:?}", ch.err());
        assert!(drive_channel(&dir.path().join("absent")).is_err());
    }
}

// ------------------------------------------------------------------ sound (RDPSND)

/// Audio frames for the tab (binary WebSocket messages):
/// 6, channels (u8), sample rate (u32 LE), then 16-bit little-endian PCM samples;
/// 7, left volume (u16 LE), right volume (u16 LE) (0..=0xFFFF).
pub const AUDIO_FRAME: u8 = 6;
pub const VOLUME_FRAME: u8 = 7;

fn pcm(rate: u32, channels: u16) -> ironrdp_rdpsnd::pdu::AudioFormat {
    ironrdp_rdpsnd::pdu::AudioFormat {
        format: ironrdp_rdpsnd::pdu::WaveFormat::PCM,
        n_channels: channels,
        n_samples_per_sec: rate,
        n_avg_bytes_per_sec: rate * u32::from(channels) * 2,
        n_block_align: channels * 2,
        bits_per_sample: 16,
        data: None,
    }
}

/// Plays the remote computer's sound in the tab: the PCM blocks are forwarded as they come,
/// the tab schedules them with Web Audio. Only uncompressed PCM is offered (LAN use).
#[derive(Debug)]
struct AudioOut {
    tx: mpsc::UnboundedSender<Vec<u8>>,
    formats: Vec<ironrdp_rdpsnd::pdu::AudioFormat>,
    /// when the audio queued so far finishes playing (estimate for the latency report)
    end: Option<std::time::Instant>,
}

impl ironrdp_rdpsnd::client::RdpsndClientHandler for AudioOut {
    fn get_flags(&self) -> ironrdp_rdpsnd::pdu::AudioFormatFlags {
        ironrdp_rdpsnd::pdu::AudioFormatFlags::VOLUME
    }

    fn get_formats(&self) -> &[ironrdp_rdpsnd::pdu::AudioFormat] {
        &self.formats
    }

    fn wave(&mut self, format: &ironrdp_rdpsnd::pdu::AudioFormat, _ts: u32, data: std::borrow::Cow<'_, [u8]>) {
        if format.format != ironrdp_rdpsnd::pdu::WaveFormat::PCM || format.bits_per_sample != 16 || format.n_channels == 0 {
            return;
        }
        if self.end.is_none() {
            log::info!("RDP : son reçu ({} Hz, {} voie(s))", format.n_samples_per_sec, format.n_channels);
        }
        let mut m = Vec::with_capacity(6 + data.len());
        m.push(AUDIO_FRAME);
        m.push(format.n_channels as u8);
        m.extend_from_slice(&format.n_samples_per_sec.to_le_bytes());
        m.extend_from_slice(&data);
        let _ = self.tx.send(m);
        let secs = data.len() as f64 / f64::from(format.n_avg_bytes_per_sec.max(1));
        let now = std::time::Instant::now();
        let start = self.end.filter(|e| *e > now).unwrap_or(now);
        self.end = Some(start + std::time::Duration::from_secs_f64(secs));
    }

    fn playback_latency(&self) -> std::time::Duration {
        self.end.map(|e| e.saturating_duration_since(std::time::Instant::now())).unwrap_or_default()
    }

    fn set_volume(&mut self, v: ironrdp_rdpsnd::pdu::VolumePdu) {
        let mut m = vec![VOLUME_FRAME];
        m.extend_from_slice(&v.volume_left.to_le_bytes());
        m.extend_from_slice(&v.volume_right.to_le_bytes());
        let _ = self.tx.send(m);
    }

    fn set_pitch(&mut self, _pitch: ironrdp_rdpsnd::pdu::PitchPdu) {}

    fn close(&mut self) {
        self.end = None;
    }
}

/// Sound played in the tab: the static RDPSND channel, the dynamic AUDIO_PLAYBACK_DVC one
/// (GNOME Remote Desktop only offers this one; Windows 8 and later try it first), and the
/// receiver of their frames. The lossy channel (AAC) is not offered: only PCM is played.
pub fn audio() -> (ironrdp_rdpsnd::client::Rdpsnd, ironrdp_rdpsnd::client::RdpsndDvc, mpsc::UnboundedReceiver<Vec<u8>>) {
    let (tx, rx) = mpsc::unbounded_channel();
    let formats = vec![pcm(44_100, 2), pcm(48_000, 2), pcm(22_050, 2)];
    let out = |tx| Box::new(AudioOut { tx, formats: formats.clone(), end: None });
    (
        ironrdp_rdpsnd::client::Rdpsnd::new(out(tx.clone())),
        ironrdp_rdpsnd::client::RdpsndDvc::new(out(tx)),
        rx,
    )
}
