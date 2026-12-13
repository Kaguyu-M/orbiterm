//! Side views of a tab: system information, RDP / VNC screens, external viewers, local ports.

use super::*;

#[tauri::command]
pub async fn monitor_sample(app: AppHandle, state: State<'_, AppState>, conn_id: String) -> AppResult<crate::monitor::RemoteStats> {
    let direct = match state.conns.lock().await.get(&conn_id) {
        Some(Conn::Ssh(c)) => Some(c.clone()),
        Some(Conn::Rdp(_)) => None,
        Some(_) => return Err(AppError::Unsupported(tr!("pas d'informations système pour ce type de session", "no system information for this session type"))),
        None => return Err(AppError::Conn(tr!("connexion fermée", "connection closed"))),
    };
    let ssh = match direct {
        Some(c) => c,
        None => {
            // RDP: one SSH connection per tab, opened on the first request
            let mut monitors = state.monitors.lock().await;
            let slot = monitors
                .remove(&conn_id)
                .unwrap_or_else(|| MonitorSlot::Unavailable(tr!("informations système désactivées pour cette session", "system information disabled for this session")));
            let (slot, res) = match slot {
                MonitorSlot::Ready(c) => (MonitorSlot::Ready(c.clone()), Ok(c)),
                MonitorSlot::Unavailable(m) => (MonitorSlot::Unavailable(m.clone()), Err(m)),
                MonitorSlot::Pending { host, username, password } => {
                    match open_monitor(&app, &state, &host, &username, &password).await {
                        Ok(c) => (MonitorSlot::Ready(c.clone()), Ok(c)),
                        Err(m) => (MonitorSlot::Unavailable(m.clone()), Err(m)),
                    }
                }
            };
            monitors.insert(conn_id.clone(), slot);
            res.map_err(AppError::Unsupported)?
        }
    };
    let out = ssh.exec_capture(&crate::monitor::command(), std::time::Duration::from_secs(10)).await?;
    Ok(crate::monitor::parse(&out))
}

async fn open_monitor(app: &AppHandle, state: &AppState, host: &str, username: &str, password: &str) -> Result<Arc<SshConnection>, String> {
    // quick probe: most desktops do not run an SSH server
    let probe = tokio::time::timeout(std::time::Duration::from_secs(3), tokio::net::TcpStream::connect((host, 22))).await;
    if !matches!(probe, Ok(Ok(_))) {
        return Err(tr!("aucun accès SSH sur {host} (port 22 fermé) : CPU / mémoire indisponibles", "no SSH access on {host} (port 22 closed): CPU / memory unavailable"));
    }
    let mut p = crate::ssh::ConnectParams::simple(
        host,
        22,
        username,
        Credentials::Password(password.to_string()),
        state.config_dir.join("known_hosts"),
    );
    p.mode = ShellMode::None;
    let prompter = make_prompter(app.clone(), state.hostkey_waiters.clone());
    let on_data: DataSink = Arc::new(|_| {});
    let on_close: CloseSink = Arc::new(|_| {});
    SshConnection::connect(p, prompter, on_data, on_close).await.map_err(|e| match e {
        AppError::AuthFailed | AppError::NeedPassword => tr!("SSH : le compte RDP est refusé, informations système indisponibles", "SSH: the RDP account is refused, system information unavailable"),
        AppError::HostKeyRejected => tr!("clé SSH refusée : informations système indisponibles", "SSH key refused: system information unavailable"),
        e => tr!("SSH : {}", "SSH: {}", e.message()),
    })
}

#[derive(Serialize)]
pub struct RdpView {
    url: String,
    width: u16,
    height: u16,
}

/// WebSocket URL (and desktop size) of an embedded RDP session.
#[tauri::command]
pub async fn rdp_url(state: State<'_, AppState>, conn_id: String) -> AppResult<RdpView> {
    match state.conn(&conn_id).await? {
        Conn::Rdp(s) => Ok(RdpView { url: s.url(), width: s.desktop.0, height: s.desktop.1 }),
        _ => Err(AppError::NotFound(conn_id)),
    }
}

/// Remote desktop with the keyboard (full screen, or a window per the session option): Windows shortcuts (Win, Alt+Tab…) go to the
/// remote computer (`on`), or back to this one. Windows only (no-op elsewhere).
#[derive(Serialize, Clone)]
#[cfg_attr(not(windows), allow(dead_code))]
struct RdpHotkey {
    conn_id: String,
    action: &'static str,
}

#[tauri::command]
pub async fn rdp_capture_keys(window: tauri::WebviewWindow, state: State<'_, AppState>, conn_id: String, on: bool) -> AppResult<()> {
    #[cfg(windows)]
    {
        use crate::keyhook::{self, HookEvent};
        if !on {
            log::info!("raccourcis Windows : rendus à cet ordinateur");
            keyhook::release_for(&conn_id);
            return Ok(());
        }
        log::info!("raccourcis Windows : envoyés à l'ordinateur distant");
        let Conn::Rdp(s) = state.conn(&conn_id).await? else {
            return Err(AppError::NotFound(conn_id));
        };
        let hwnd = window.hwnd().map_err(|e| AppError::Conn(e.to_string()))?.0 as isize;
        let app = window.app_handle().clone();
        keyhook::capture(
            &conn_id.clone(),
            hwnd,
            Box::new(move |ev| match ev {
                HookEvent::Key(sc, up) => s.key(sc, up),
                HookEvent::CtrlAltDel => s.ctrl_alt_del(),
                HookEvent::ToggleFullScreen => {
                    let _ = app.emit("rdp-hotkey", RdpHotkey { conn_id: conn_id.clone(), action: "toggle-full" });
                }
            }),
        );
    }
    // Linux: a keyboard grab of the window. On Wayland GTK then asks the compositor to inhibit
    // its shortcuts (Hyprland, KDE; GNOME asks the user once), on X11 the window manager's
    // shortcuts are grabbed; the keys reach the remote desktop through the web view.
    #[cfg(target_os = "linux")]
    {
        let _ = state;
        static OWNER: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
        {
            let mut owner = OWNER.lock().unwrap_or_else(|e| e.into_inner());
            if on {
                *owner = Some(conn_id.clone());
            } else if owner.as_deref() == Some(conn_id.as_str()) {
                *owner = None;
            } else {
                return Ok(()); // another tab took the capture over
            }
        }
        let w = window.clone();
        window
            .run_on_main_thread(move || {
                use gtk::prelude::*;
                let Ok(gtk_window) = w.gtk_window() else { return };
                let Some(seat) = gtk::gdk::Display::default().and_then(|d| d.default_seat()) else { return };
                if on {
                    let Some(gdk_window) = gtk_window.window() else { return };
                    let status = seat.grab(&gdk_window, gtk::gdk::SeatCapabilities::KEYBOARD, false, None, None, None);
                    if status != gtk::gdk::GrabStatus::Success {
                        log::warn!("raccourcis du système : prise du clavier refusée ({status:?})");
                    }
                } else {
                    seat.ungrab();
                }
            })
            .map_err(|e| AppError::Conn(e.to_string()))?;
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = (window, state, conn_id, on);
    Ok(())
}

/// WebSocket URL the VNC viewer connects to.
#[tauri::command]
pub async fn vnc_url(state: State<'_, AppState>, conn_id: String) -> AppResult<String> {
    match state.conn(&conn_id).await? {
        Conn::Vnc(b) => Ok(b.url()),
        _ => Err(AppError::NotFound(conn_id)),
    }
}

pub(super) fn vnc_account(session_id: &str) -> String {
    format!("{session_id}#vnc")
}

/// VNC password remembered for a saved session (keyring), if any.
#[tauri::command]
pub async fn vnc_password_get(state: State<'_, AppState>, session_id: String) -> AppResult<Option<String>> {
    let store = state.store.lock().await;
    match store.session(&session_id) {
        Ok(s) if s.kind == "vnc" && s.remember_password => secrets::get_password(&vnc_account(&session_id)),
        _ => Ok(None),
    }
}

#[tauri::command]
pub async fn vnc_password_set(session_id: String, password: Option<String>) -> AppResult<()> {
    match password {
        Some(p) => secrets::set_password(&vnc_account(&session_id), &p),
        None => secrets::delete_password(&vnc_account(&session_id)),
    }
}

/// Whether the external window (mstsc) of a tab is still open.
#[tauri::command]
pub async fn external_running(state: State<'_, AppState>, conn_id: String) -> AppResult<bool> {
    match state.conn(&conn_id).await {
        Ok(Conn::External(p)) => Ok(p.running()),
        _ => Ok(false),
    }
}

#[tauri::command]
pub async fn local_shells() -> AppResult<Vec<LocalShell>> {
    Ok(tokio::task::spawn_blocking(pty::local_shells).await.unwrap_or_default())
}

#[tauri::command]
pub async fn serial_ports() -> AppResult<Vec<String>> {
    Ok(tokio::task::spawn_blocking(crate::serial::list_ports).await.unwrap_or_default())
}

