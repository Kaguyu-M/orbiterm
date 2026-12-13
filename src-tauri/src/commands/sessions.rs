//! Sessions, folders, saved passwords, import, macros, configuration export / import.

use super::*;

// ---------------------------------------------------------------- sessions

/// Language of the messages sent to the interface ("fr" or "en").
#[tauri::command]
pub fn set_lang(lang: String) {
    crate::i18n::set_lang(&lang);
}

#[tauri::command]
pub async fn sessions_load(state: State<'_, AppState>) -> AppResult<Store> {
    state.refresh_ssh_config().await;
    Ok(state.store.lock().await.with_linked())
}

/// The hosts of ~/.ssh/config are read from the file: changed there, or copied.
fn not_linked(id: &str, folder: &str) -> AppResult<()> {
    if id.starts_with(crate::ssh_config::LINKED_PREFIX) || id == crate::ssh_config::LINKED_FOLDER {
        return Err(AppError::Config(
            tr!("cet hôte vient de ~/.ssh/config : modifiez ce fichier, ou faites-en une copie dans vos sessions", "this host comes from ~/.ssh/config: edit that file, or make a copy of it in your sessions"),
        ));
    }
    if folder == crate::ssh_config::LINKED_FOLDER {
        return Err(AppError::Config(tr!("le dossier ~/.ssh/config ne montre que les hôtes de ce fichier", "the ~/.ssh/config folder only shows the hosts of that file")));
    }
    Ok(())
}

#[tauri::command]
pub async fn session_save(state: State<'_, AppState>, session: Session) -> AppResult<Session> {
    not_linked(&session.id, &session.folder)?;
    let mut store = state.store.lock().await;
    let saved = store.upsert_session(session);
    if !saved.remember_password {
        let _ = secrets::delete_password(&saved.id);
    }
    store.save(&state.config_dir)?;
    Ok(saved)
}

#[tauri::command]
pub async fn session_delete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    not_linked(&id, "")?;
    let mut store = state.store.lock().await;
    store.delete_session(&id);
    store.save(&state.config_dir)?;
    forget_session_secrets(&id);
    Ok(())
}

#[tauri::command]
pub async fn folder_save(state: State<'_, AppState>, folder: Folder) -> AppResult<Folder> {
    not_linked(&folder.id, &folder.parent)?;
    let mut store = state.store.lock().await;
    let saved = store.upsert_folder(folder)?;
    store.save(&state.config_dir)?;
    Ok(saved)
}

#[tauri::command]
pub async fn folder_delete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    not_linked(&id, "")?;
    let mut store = state.store.lock().await;
    for sid in store.delete_folder(&id) {
        forget_session_secrets(&sid);
    }
    store.save(&state.config_dir)?;
    Ok(())
}

#[tauri::command]
pub async fn password_forget(id: String) -> AppResult<()> {
    secrets::delete_password(&id)
}

/// Removes every password a session may own in the keyring.
fn forget_session_secrets(id: &str) {
    for account in [id.to_string(), vnc_account(id), rd_gateway_account(id)] {
        let _ = secrets::delete_password(&account);
    }
    for i in 0..crate::jumpchain::MAX_HOPS {
        let _ = secrets::delete_password(&crate::jumpchain::hop_account(id, i));
    }
}

/// A password kept in the system keyring — never its value.
#[derive(Debug, Clone, Serialize)]
pub struct SavedSecret {
    /// keyring account
    pub account: String,
    /// "session", "jump" (SSH gateway), "vnc", "gateway" (RD Gateway) or "server"
    pub role: String,
    /// session or built-in server name
    pub name: String,
    /// session kind ("ssh", "rdp"…), empty for servers
    pub kind: String,
    pub user: String,
    pub host: String,
}

/// Every keyring account Orbiterm may use, whether a password is stored there or not.
fn secret_candidates(store: &Store) -> Vec<SavedSecret> {
    let mut out = Vec::new();
    for s in store.sessions.iter().chain(&store.linked) {
        let mut push = |account: String, role: &str, user: &str, host: String| {
            out.push(SavedSecret { account, role: role.into(), name: s.name.clone(), kind: s.kind.clone(), user: user.into(), host })
        };
        push(s.id.clone(), "session", &s.username, format!("{}:{}", s.host, s.port));
        let user = s.opt("jump_user").trim();
        let user = if user.is_empty() { s.username.trim() } else { user };
        let port = s.opt("jump_port").trim().parse().unwrap_or(22);
        if let Ok(hops) = crate::jumpchain::parse(s.opt("jump_host"), user, port) {
            for (i, hop) in hops.iter().enumerate() {
                let host = if hop.port == 22 { hop.host.clone() } else { format!("{}:{}", hop.host, hop.port) };
                push(crate::jumpchain::hop_account(&s.id, i), "jump", &hop.user, host);
            }
        }
        if s.kind == "vnc" {
            push(vnc_account(&s.id), "vnc", "", format!("{}:{}", s.host, s.port));
        }
        let gw = s.opt("rdp_gateway").trim().to_string();
        if s.kind == "rdp" && !gw.is_empty() {
            let user = s.opt("rdp_gateway_user").trim();
            push(rd_gateway_account(&s.id), "gateway", if user.is_empty() { &s.username } else { user }, gw);
        }
    }
    for kind in crate::servers::ALL {
        out.push(SavedSecret {
            account: kind.secret_key(),
            role: "server".into(),
            name: tr!("Serveur {}", "{} server", kind.label()),
            kind: String::new(),
            user: String::new(),
            host: tr!("ce poste", "this computer"),
        });
    }
    out
}

/// Passwords currently stored in the keyring (the values stay there).
#[tauri::command]
pub async fn passwords_list(state: State<'_, AppState>) -> AppResult<Vec<SavedSecret>> {
    let candidates = secret_candidates(&*state.store.lock().await);
    let mut out = Vec::new();
    for c in candidates {
        if secrets::get_password(&c.account)?.is_some() {
            out.push(c);
        }
    }
    Ok(out)
}

fn known_secret(store: &Store, account: &str) -> AppResult<()> {
    if secret_candidates(store).iter().any(|c| c.account == account) {
        Ok(())
    } else {
        Err(AppError::Config(tr!("mot de passe inconnu d'Orbiterm", "password unknown to Orbiterm")))
    }
}

/// Replaces a stored password (only for an account Orbiterm owns).
#[tauri::command]
pub async fn password_replace(state: State<'_, AppState>, account: String, password: String) -> AppResult<()> {
    known_secret(&*state.store.lock().await, &account)?;
    if password.is_empty() {
        return Err(AppError::Config(tr!("mot de passe vide", "empty password")));
    }
    secrets::set_password(&account, &password)
}

/// Removes stored passwords (only accounts Orbiterm owns). Returns how many were removed.
#[tauri::command]
pub async fn passwords_remove(state: State<'_, AppState>, accounts: Vec<String>) -> AppResult<usize> {
    let store = state.store.lock().await;
    let mut n = 0;
    for a in &accounts {
        known_secret(&store, a)?;
        if secrets::get_password(a)?.is_some() {
            secrets::delete_password(a)?;
            n += 1;
        }
    }
    Ok(n)
}

/// Copies the remembered passwords (session + jump host) of a saved session
/// to another one, inside the keyring (the secrets never reach the UI).
/// Returns true when a session password was copied.
#[tauri::command]
pub async fn password_copy(state: State<'_, AppState>, from: String, to: String) -> AppResult<bool> {
    {
        let store = state.store.lock().await;
        let (src, dst) = (store.session(&from)?, store.session(&to)?);
        if !src.remember_password || !dst.remember_password {
            return Ok(false);
        }
    }
    let mut copied = false;
    if let Some(pw) = secrets::get_password(&from)? {
        secrets::set_password(&to, &pw)?;
        copied = true;
    }
    for i in 0..crate::jumpchain::MAX_HOPS {
        let (a, b) = (crate::jumpchain::hop_account(&from, i), crate::jumpchain::hop_account(&to, i));
        if let Some(pw) = secrets::get_password(&a)? {
            secrets::set_password(&b, &pw)?;
        }
    }
    Ok(copied)
}

// ---------------------------------------------------------------- import / macros

#[tauri::command]
pub async fn import_sources() -> AppResult<Vec<importer::ImportSource>> {
    tokio::task::spawn_blocking(importer::detect).await.map_err(|e| AppError::Conn(e.to_string()))
}

#[tauri::command]
pub async fn import_run(
    state: State<'_, AppState>,
    source: String,
    path: Option<String>,
) -> AppResult<importer::ImportReport> {
    let (root, batch) =
        tokio::task::spawn_blocking(move || importer::load(&source, path.as_deref()))
            .await
            .map_err(|e| AppError::Conn(e.to_string()))??;
    let mut store = state.store.lock().await;
    let report = importer::apply(&mut store, &format!("Import {root}"), batch);
    store.save(&state.config_dir)?;
    Ok(report)
}

#[tauri::command]
pub async fn macro_save(state: State<'_, AppState>, m: Macro) -> AppResult<Macro> {
    let mut store = state.store.lock().await;
    let saved = store.upsert_macro(m);
    store.save(&state.config_dir)?;
    Ok(saved)
}

#[tauri::command]
pub async fn macro_delete(state: State<'_, AppState>, id: String) -> AppResult<()> {
    let mut store = state.store.lock().await;
    store.delete_macro(&id);
    store.save(&state.config_dir)?;
    Ok(())
}

#[tauri::command]
pub async fn config_path(state: State<'_, AppState>) -> AppResult<String> {
    Ok(state.config_dir.to_string_lossy().into_owned())
}


// ---------------------------------------------------------------- configuration export / import

/// Writes sessions, folders, macros, tunnels (and the interface settings when given) to `path`.
#[tauri::command]
pub async fn config_export(state: State<'_, AppState>, path: String, prefs: Option<serde_json::Value>) -> AppResult<()> {
    let store = state.store.lock().await.clone();
    bundle::export(std::path::Path::new(&path), &store, prefs, env!("CARGO_PKG_VERSION"))
}

#[derive(Serialize)]
pub struct ConfigImport {
    pub stats: bundle::MergeStats,
    /// interface settings found in the file (applied by the interface if asked)
    pub prefs: Option<serde_json::Value>,
}

/// Adds the content of a configuration file to the current one (nothing is replaced).
#[tauri::command]
pub async fn config_import(state: State<'_, AppState>, path: String) -> AppResult<ConfigImport> {
    let b = bundle::read(std::path::Path::new(&path))?;
    let mut store = state.store.lock().await;
    let stats = bundle::merge(&mut store, &b.store);
    store.save(&state.config_dir)?;
    Ok(ConfigImport { stats, prefs: b.prefs })
}

/// Writes sessions in a file: the folder `folder` with all it contains ("" = every session),
/// or the sessions `sessions`. No password, no interface setting. Returns the number of sessions.
#[tauri::command]
pub async fn sessions_export(state: State<'_, AppState>, path: String, sessions: Vec<String>, folder: Option<String>) -> AppResult<usize> {
    let part = bundle::subset(&*state.store.lock().await, &sessions, folder.as_deref());
    if part.sessions.is_empty() {
        return Err(AppError::Config(tr!("aucune session à exporter", "no session to export")));
    }
    bundle::export(std::path::Path::new(&path), &part, None, env!("CARGO_PKG_VERSION"))?;
    Ok(part.sessions.len())
}

/// Adds the sessions of a file under the folder `folder` ("" = root). Nothing is replaced.
#[tauri::command]
pub async fn sessions_import(state: State<'_, AppState>, path: String, folder: String) -> AppResult<bundle::MergeStats> {
    let b = bundle::read(std::path::Path::new(&path))?;
    let mut store = state.store.lock().await;
    let stats = bundle::merge_into(&mut store, &b.store, &folder);
    store.save(&state.config_dir)?;
    Ok(stats)
}

