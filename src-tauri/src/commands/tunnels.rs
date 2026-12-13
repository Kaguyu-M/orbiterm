//! Port forwardings and standalone tunnels.

use super::*;

// ---------------------------------------------------------------- tunnels

/// Port forwardings currently active on a terminal connection.
#[tauri::command]
pub async fn term_forwards(state: State<'_, AppState>, conn_id: String) -> AppResult<Vec<ActiveForward>> {
    Ok(state.ssh(&conn_id).await?.active_forwards())
}

#[derive(Serialize)]
pub struct TunnelStatus {
    #[serde(flatten)]
    pub tunnel: Tunnel,
    pub running: bool,
    pub port: u16,
}

#[tauri::command]
pub async fn tunnels_list(state: State<'_, AppState>) -> AppResult<Vec<TunnelStatus>> {
    let tunnels = state.store.lock().await.tunnels.clone();
    let mut running = state.tunnels.lock().await;
    // forget tunnels whose SSH connection dropped
    running.retain(|_, c| !c.is_closed());
    Ok(tunnels
        .into_iter()
        .map(|t| {
            let conn = running.get(&t.id);
            let port = conn.and_then(|c| c.active_forwards().first().map(|f| f.port)).unwrap_or(0);
            TunnelStatus { running: conn.is_some(), port, tunnel: t }
        })
        .collect())
}

#[tauri::command]
pub async fn tunnel_save(state: State<'_, AppState>, tunnel: Tunnel) -> AppResult<Tunnel> {
    let mut store = state.store.lock().await;
    let saved = store.upsert_tunnel(tunnel);
    store.save(&state.config_dir)?;
    Ok(saved)
}

#[tauri::command]
pub async fn tunnel_delete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    tunnel_stop(state.clone(), id.clone()).await?;
    let mut store = state.store.lock().await;
    store.delete_tunnel(&id);
    store.save(&state.config_dir)
}

#[derive(Deserialize)]
pub struct TunnelStartArgs {
    pub id: String,
    pub password: Option<String>,
    pub passphrase: Option<String>,
    pub jump_password: Option<String>,
    #[serde(default)]
    pub hop_passwords: BTreeMap<usize, String>,
    #[serde(default)]
    pub remember: bool,
}

#[tauri::command]
pub async fn tunnel_start(app: AppHandle, state: State<'_, AppState>, args: TunnelStartArgs) -> AppResult<u16> {
    if let Some(c) = state.tunnels.lock().await.get(&args.id)
        && !c.is_closed()
    {
        return Ok(c.active_forwards().first().map(|f| f.port).unwrap_or(0));
    }
    let (tunnel, session) = {
        let store = state.store.lock().await;
        let t = store.tunnels.iter().find(|t| t.id == args.id).cloned().ok_or_else(|| AppError::NotFound(args.id.clone()))?;
        let s = store.session(&t.session_id)?.clone();
        (t, s)
    };
    if session.kind != "ssh" {
        return Err(AppError::Config(tr!("la session « {} » n'est pas une session SSH", "the session “{}” is not an SSH session", session.name)));
    }
    let creds = SshSecrets {
        password: args.password,
        passphrase: args.passphrase,
        jump_password: args.jump_password,
        hop_passwords: args.hop_passwords,
        remember: args.remember,
    };
    let quiet_data: DataSink = Arc::new(|_| {});
    let quiet_close: CloseSink = Arc::new(|_| {});
    let conn = open_ssh(&app, &state, &session, &creds, ShellMode::None, 80, 24, quiet_data, quiet_close).await?;
    match conn.start_forward(&tunnel.forward).await {
        Ok(port) => {
            state.tunnels.lock().await.insert(tunnel.id.clone(), conn);
            Ok(port)
        }
        Err(e) => {
            conn.disconnect().await;
            Err(e)
        }
    }
}

#[tauri::command]
pub async fn tunnel_stop(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let conn = state.tunnels.lock().await.remove(&id);
    if let Some(c) = conn {
        c.disconnect().await;
    }
    Ok(())
}

