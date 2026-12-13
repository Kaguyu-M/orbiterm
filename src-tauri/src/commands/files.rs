//! Remote files (SFTP, SCP, FTP) and the text editor.

use super::*;

// ---------------------------------------------------------------- sftp

// The "sftp_*" commands serve every file browser: SFTP over SSH, or FTP.

#[tauri::command]
pub async fn sftp_home(state: State<'_, AppState>, conn_id: String) -> AppResult<String> {
    match state.files(&conn_id).await? {
        Files::Sftp(s) => sftp::home(&s).await,
        Files::Scp(c) => scp::home(&c).await,
        Files::Ftp(f) => Ok(f.home()),
    }
}

/// How the file browser of a tab reaches the files: "sftp", "scp" (SSH without SFTP) or "ftp".
#[tauri::command]
pub async fn sftp_mode(state: State<'_, AppState>, conn_id: String) -> AppResult<String> {
    Ok(match state.files(&conn_id).await? {
        Files::Sftp(_) => "sftp",
        Files::Scp(_) => "scp",
        Files::Ftp(_) => "ftp",
    }
    .into())
}

#[tauri::command]
pub async fn sftp_list(state: State<'_, AppState>, conn_id: String, path: String) -> AppResult<Vec<Entry>> {
    match state.files(&conn_id).await? {
        Files::Sftp(s) => sftp::list(&s, &path).await,
        Files::Scp(c) => scp::list(&c, &path).await,
        Files::Ftp(f) => f.list(&path).await,
    }
}

#[tauri::command]
pub async fn sftp_mkdir(state: State<'_, AppState>, conn_id: String, path: String) -> AppResult<()> {
    match state.files(&conn_id).await? {
        Files::Sftp(s) => sftp::mkdir(&s, &path).await,
        Files::Scp(c) => scp::mkdir(&c, &path).await,
        Files::Ftp(f) => f.mkdir(&path).await,
    }
}

#[tauri::command]
pub async fn sftp_rename(state: State<'_, AppState>, conn_id: String, from: String, to: String) -> AppResult<()> {
    match state.files(&conn_id).await? {
        Files::Sftp(s) => sftp::rename(&s, &from, &to).await,
        Files::Scp(c) => scp::rename(&c, &from, &to).await,
        Files::Ftp(f) => f.rename(&from, &to).await,
    }
}

#[tauri::command]
pub async fn sftp_remove(state: State<'_, AppState>, conn_id: String, path: String) -> AppResult<()> {
    match state.files(&conn_id).await? {
        Files::Sftp(s) => sftp::remove(&s, &path).await,
        Files::Scp(c) => scp::remove(&c, &path).await,
        Files::Ftp(f) => f.remove(&path).await,
    }
}

#[derive(Clone, Serialize)]
struct TransferProgress {
    transfer_id: String,
    done: u64,
    total: u64,
}

fn progress_emitter(app: AppHandle, transfer_id: String) -> impl Fn(u64, u64) + Send + Sync {
    let last = std::sync::Mutex::new(std::time::Instant::now() - Duration::from_secs(1));
    move |done, total| {
        // throttle to ~10 events/s, but always send the final one
        let mut l = last.lock().unwrap();
        if done >= total || l.elapsed() >= Duration::from_millis(100) {
            *l = std::time::Instant::now();
            let _ = app.emit("transfer-progress", TransferProgress { transfer_id: transfer_id.clone(), done, total });
        }
    }
}

/// Downloads `remote` into the local directory `local_dir` (keeps the remote file name).
#[tauri::command]
pub async fn sftp_download(
    app: AppHandle,
    state: State<'_, AppState>,
    conn_id: String,
    remote: String,
    local_dir: String,
    transfer_id: String,
) -> AppResult<String> {
    let files = state.files(&conn_id).await?;
    let name = remote.rsplit('/').next().unwrap_or("").to_string();
    let local = sftp::safe_local_join(std::path::Path::new(&local_dir), &name)?;
    let progress = progress_emitter(app, transfer_id);
    match files {
        Files::Sftp(s) => sftp::download(&s, &remote, &local, &progress).await?,
        Files::Scp(c) => scp::download(&c, &remote, &local, &progress).await?,
        Files::Ftp(f) => f.download(&remote, &local, &progress).await?,
    }
    Ok(local.to_string_lossy().into_owned())
}

/// Uploads the local file `local` into the remote directory `remote_dir`.
#[tauri::command]
pub async fn sftp_upload(
    app: AppHandle,
    state: State<'_, AppState>,
    conn_id: String,
    local: String,
    remote_dir: String,
    transfer_id: String,
) -> AppResult<String> {
    let files = state.files(&conn_id).await?;
    let local_path = PathBuf::from(&local);
    let name = local_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| AppError::InvalidPath(local.clone()))?;
    let remote = sftp::remote_join(&remote_dir, &name);
    let progress = progress_emitter(app, transfer_id);
    match files {
        Files::Sftp(s) => sftp::upload(&s, &local_path, &remote, &progress).await?,
        Files::Scp(c) => scp::upload(&c, &local_path, &remote, &progress).await?,
        Files::Ftp(f) => f.upload(&local_path, &remote, &progress).await?,
    }
    Ok(remote)
}

impl Files {
    async fn list(&self, path: &str) -> AppResult<Vec<Entry>> {
        match self {
            Files::Sftp(s) => sftp::list(s, path).await,
            Files::Scp(c) => scp::list(c, path).await,
            Files::Ftp(f) => f.list(path).await,
        }
    }

    async fn mkdir(&self, path: &str) -> AppResult<()> {
        match self {
            Files::Sftp(s) => sftp::mkdir(s, path).await,
            Files::Scp(c) => scp::mkdir(c, path).await,
            Files::Ftp(f) => f.mkdir(path).await,
        }
    }

    async fn download(&self, remote: &str, local: &std::path::Path, progress: &(dyn Fn(u64, u64) + Send + Sync)) -> AppResult<()> {
        match self {
            Files::Sftp(s) => sftp::download(s, remote, local, progress).await,
            Files::Scp(c) => scp::download(c, remote, local, progress).await,
            Files::Ftp(f) => f.download(remote, local, progress).await,
        }
    }

    async fn upload(&self, local: &std::path::Path, remote: &str, progress: &(dyn Fn(u64, u64) + Send + Sync)) -> AppResult<()> {
        match self {
            Files::Sftp(s) => sftp::upload(s, local, remote, progress).await,
            Files::Scp(c) => scp::upload(c, local, remote, progress).await,
            Files::Ftp(f) => f.upload(local, remote, progress).await,
        }
    }
}

/// Changes the permissions of a remote file or folder (octal mode, e.g. 0o755).
#[tauri::command]
pub async fn sftp_chmod(state: State<'_, AppState>, conn_id: String, path: String, mode: u32) -> AppResult<()> {
    match state.files(&conn_id).await? {
        Files::Sftp(s) => sftp::chmod(&s, &path, mode).await,
        Files::Scp(c) => scp::chmod(&c, &path, mode).await,
        Files::Ftp(f) => f.chmod(&path, mode).await,
    }
}

/// Creates an empty remote file.
#[tauri::command]
pub async fn sftp_touch(state: State<'_, AppState>, conn_id: String, path: String) -> AppResult<()> {
    match state.files(&conn_id).await? {
        Files::Sftp(s) => sftp::touch(&s, &path).await,
        Files::Scp(c) => scp::touch(&c, &path).await,
        Files::Ftp(f) => f.touch(&path).await,
    }
}

/// Result of a folder transfer.
#[derive(Serialize)]
pub struct TreeTransfer {
    /// local or remote folder created
    pub target: String,
    pub files: u32,
    pub bytes: u64,
    /// symbolic links and special files left out
    pub skipped: u32,
}

/// Lists a remote tree: (relative directories, (relative file, remote path, size)), links skipped.
async fn remote_tree(files: &Files, root: &str) -> AppResult<(Vec<String>, Vec<(String, String, u64)>, u32)> {
    let (mut dirs, mut out, mut skipped) = (Vec::new(), Vec::new(), 0u32);
    let mut stack = vec![(root.to_string(), String::new())];
    while let Some((dir, rel)) = stack.pop() {
        for e in files.list(&dir).await? {
            if e.name == "." || e.name == ".." {
                continue;
            }
            let r = if rel.is_empty() { e.name.clone() } else { format!("{rel}/{}", e.name) };
            match e.kind.as_str() {
                "dir" => {
                    dirs.push(r.clone());
                    stack.push((e.path.clone(), r));
                }
                "file" => out.push((r, e.path.clone(), e.size)),
                _ => skipped += 1,
            }
        }
    }
    Ok((dirs, out, skipped))
}

/// Local path of a relative remote path under `base` (each part checked: no "..", no separators).
fn local_under(base: &std::path::Path, rel: &str) -> AppResult<PathBuf> {
    let mut p = base.to_path_buf();
    for part in rel.split('/') {
        p = sftp::safe_local_join(&p, part)?;
    }
    Ok(p)
}

/// Downloads a remote folder (recursively) into `local_dir`/<folder name>. When that folder
/// is already there, fails with `Exists` unless `replace`: the trees are then merged, files
/// already present replaced, the others kept.
#[tauri::command]
pub async fn sftp_download_dir(
    app: AppHandle,
    state: State<'_, AppState>,
    conn_id: String,
    remote: String,
    local_dir: String,
    transfer_id: String,
    replace: Option<bool>,
) -> AppResult<TreeTransfer> {
    let files = state.files(&conn_id).await?;
    download_tree(&files, &remote, std::path::Path::new(&local_dir), replace.unwrap_or(false), &progress_emitter(app, transfer_id)).await
}

/// Body of `sftp_download_dir` (see there).
pub async fn download_tree(
    files: &Files,
    remote: &str,
    local_dir: &std::path::Path,
    replace: bool,
    progress: &(dyn Fn(u64, u64) + Send + Sync),
) -> AppResult<TreeTransfer> {
    let name = remote.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string();
    let target = sftp::safe_local_join(local_dir, &name)?;
    if target.exists() {
        if !target.is_dir() {
            return Err(AppError::Config(tr!("{} existe déjà sur ce poste et n'est pas un dossier", "{} already exists on this computer and is not a folder", target.display())));
        }
        if !replace {
            return Err(AppError::Exists(tr!("{} (sur ce poste)", "{} (on this computer)", target.display())));
        }
    }
    let (dirs, list, skipped) = remote_tree(files, remote).await?;
    let total: u64 = list.iter().map(|f| f.2).sum();
    std::fs::create_dir_all(&target)?;
    for d in &dirs {
        std::fs::create_dir_all(local_under(&target, d)?)?;
    }
    let mut done = 0u64;
    for (rel, path, size) in &list {
        let local = local_under(&target, rel)?;
        let base = done;
        files.download(path, &local, &|d, _| progress(base + d, total.max(1))).await?;
        done += size;
    }
    progress(total, total);
    Ok(TreeTransfer { target: target.to_string_lossy().into_owned(), files: list.len() as u32, bytes: total, skipped })
}

/// Uploads a local folder (recursively) into `remote_dir`/<folder name>. When that folder
/// is already on the server, fails with `Exists` unless `replace`: the trees are then merged,
/// files already present replaced, the others kept (as FileZilla or MobaXterm do).
#[tauri::command]
pub async fn sftp_upload_dir(
    app: AppHandle,
    state: State<'_, AppState>,
    conn_id: String,
    local: String,
    remote_dir: String,
    transfer_id: String,
    replace: Option<bool>,
) -> AppResult<TreeTransfer> {
    let files = state.files(&conn_id).await?;
    upload_tree(&files, std::path::Path::new(&local), &remote_dir, replace.unwrap_or(false), &progress_emitter(app, transfer_id)).await
}

/// Body of `sftp_upload_dir` (see there).
pub async fn upload_tree(
    files: &Files,
    local: &std::path::Path,
    remote_dir: &str,
    replace: bool,
    progress: &(dyn Fn(u64, u64) + Send + Sync),
) -> AppResult<TreeTransfer> {
    let root = local.to_path_buf();
    let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or_else(|| AppError::InvalidPath(local.display().to_string()))?;
    let target = sftp::remote_join(remote_dir, &name);
    // folders already on the server when merging: not created again
    let mut existing = std::collections::HashSet::new();
    if let Some(e) = files.list(remote_dir).await?.into_iter().find(|e| e.name == name) {
        if e.kind != "dir" {
            return Err(AppError::Config(tr!("{target} existe déjà sur le serveur et n'est pas un dossier", "{target} already exists on the server and is not a folder")));
        }
        if !replace {
            return Err(AppError::Exists(tr!("{target} (sur le serveur)", "{target} (on the server)")));
        }
        existing.insert(String::new());
        existing.extend(remote_tree(files, &target).await?.0);
    }
    // local tree (symbolic links left out)
    let (mut dirs, mut list, mut skipped) = (Vec::new(), Vec::new(), 0u32);
    let mut stack = vec![(root.clone(), String::new())];
    while let Some((dir, rel)) = stack.pop() {
        for e in std::fs::read_dir(&dir)? {
            let e = e?;
            let n = e.file_name().to_string_lossy().into_owned();
            let r = if rel.is_empty() { n.clone() } else { format!("{rel}/{n}") };
            let t = e.file_type()?;
            if t.is_dir() {
                dirs.push(r.clone());
                stack.push((e.path(), r));
            } else if t.is_file() {
                list.push((r, e.path(), e.metadata()?.len()));
            } else {
                skipped += 1;
            }
        }
    }
    let total: u64 = list.iter().map(|f| f.2).sum();
    if !existing.contains("") {
        files.mkdir(&target).await?;
    }
    dirs.sort();
    for d in dirs.iter().filter(|d| !existing.contains(*d)) {
        files.mkdir(&format!("{target}/{d}")).await?;
    }
    let mut done = 0u64;
    for (rel, path, size) in &list {
        let base = done;
        files.upload(path, &format!("{target}/{rel}"), &|d, _| progress(base + d, total.max(1))).await?;
        done += size;
    }
    progress(total, total);
    Ok(TreeTransfer { target, files: list.len() as u32, bytes: total, skipped })
}

#[derive(Clone, Serialize)]
struct ExternalSaved {
    conn_id: String,
    remote: String,
    ok: bool,
    message: String,
}

/// Opens a remote file with the program associated on this computer (downloaded to a
/// temporary folder); every time the file is saved there, it is sent back to the server
/// (event "external-saved"). Watching stops when the tab is closed.
#[tauri::command]
pub async fn sftp_open_external(app: AppHandle, state: State<'_, AppState>, conn_id: String, remote: String) -> AppResult<String> {
    let files = state.files(&conn_id).await?;
    let name = remote.rsplit('/').next().unwrap_or("").to_string();
    let dir = std::env::temp_dir().join("orbiterm-ouverts").join(crate::config::new_id("f"));
    std::fs::create_dir_all(&dir)?;
    let local = sftp::safe_local_join(&dir, &name)?;
    files.download(&remote, &local, &|_, _| {}).await?;
    let modified = |p: &std::path::Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let mut last = modified(&local);
    {
        use tauri_plugin_opener::OpenerExt;
        app.opener()
            .open_path(local.to_string_lossy(), None::<&str>)
            .map_err(|e| AppError::Conn(tr!("ouverture de {name} : {e}", "opening {name}: {e}")))?;
    }
    let path = local.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            let state = app.state::<AppState>();
            let Ok(files) = state.files(&conn_id).await else { break };
            let now = modified(&path);
            if now.is_none() || now == last {
                continue;
            }
            // let the editor finish writing
            tokio::time::sleep(Duration::from_millis(500)).await;
            last = modified(&path);
            let r = files.upload(&path, &remote, &|_, _| {}).await;
            let _ = app.emit(
                "external-saved",
                ExternalSaved {
                    conn_id: conn_id.clone(),
                    remote: remote.clone(),
                    ok: r.is_ok(),
                    message: r.err().map(|e| e.to_string()).unwrap_or_default(),
                },
            );
        }
        let _ = std::fs::remove_dir_all(path.parent().unwrap_or(&path));
    });
    Ok(local.to_string_lossy().into_owned())
}

/// Current folder of the shell of an SSH tab (None when the server cannot tell).
#[tauri::command]
pub async fn ssh_cwd(state: State<'_, AppState>, conn_id: String) -> AppResult<Option<String>> {
    state.ssh(&conn_id).await?.shell_cwd().await
}

// ---------------------------------------------------------------- text editor

/// Temporary copy used to read / write a remote file through the file connection.
fn edit_temp() -> AppResult<(tempfile::TempDir, PathBuf)> {
    let dir = tempfile::Builder::new().prefix("orbiterm-edit").tempdir()?;
    let p = dir.path().join("file");
    Ok((dir, p))
}

/// Reads a text file: local when `conn_id` is empty, else through the SFTP / FTP connection.
#[tauri::command]
pub async fn text_read(state: State<'_, AppState>, conn_id: String, path: String) -> AppResult<editor::TextFile> {
    let bytes = if conn_id.is_empty() {
        let len = tokio::fs::metadata(&path).await?.len();
        if len > editor::MAX_BYTES {
            return Err(AppError::Unsupported(tr!("fichier trop volumineux pour l'éditeur (20 Mo au plus)", "file too large for the editor (20 MB at most)")));
        }
        tokio::fs::read(&path).await?
    } else {
        let files = state.files(&conn_id).await?;
        let (_dir, tmp) = edit_temp()?;
        let too_big = AppError::Unsupported(tr!("fichier trop volumineux pour l'éditeur (20 Mo au plus)", "file too large for the editor (20 MB at most)"));
        let check = |_: u64, _: u64| {};
        match files {
            Files::Sftp(s) => {
                if s.metadata(path.as_str()).await?.size.unwrap_or(0) > editor::MAX_BYTES {
                    return Err(too_big);
                }
                sftp::download(&s, &path, &tmp, &check).await?
            }
            Files::Scp(c) => scp::download(&c, &path, &tmp, &check).await?,
            Files::Ftp(f) => f.download(&path, &tmp, &check).await?,
        }
        let b = tokio::fs::read(&tmp).await?;
        if b.len() as u64 > editor::MAX_BYTES {
            return Err(too_big);
        }
        b
    };
    editor::decode(&bytes)
}

/// Writes a text file back with its original encoding and line endings.
#[tauri::command]
pub async fn text_write(state: State<'_, AppState>, conn_id: String, path: String, file: editor::TextFile) -> AppResult<()> {
    let bytes = editor::encode(&file)?;
    if conn_id.is_empty() {
        let p = PathBuf::from(&path);
        return tokio::task::spawn_blocking(move || editor::write_local(&p, &bytes))
            .await
            .map_err(|e| AppError::Conn(e.to_string()))?;
    }
    let files = state.files(&conn_id).await?;
    let (_dir, tmp) = edit_temp()?;
    tokio::fs::write(&tmp, &bytes).await?;
    let none = |_: u64, _: u64| {};
    match files {
        Files::Sftp(s) => sftp::upload(&s, &tmp, &path, &none).await,
        Files::Scp(c) => scp::upload(&c, &tmp, &path, &none).await,
        Files::Ftp(f) => f.upload(&tmp, &path, &none).await,
    }
}

