//! Local files: ZMODEM sending, the local explorer, folder comparison, background images.

use super::*;

#[derive(Serialize)]
pub struct LocalFileInfo {
    pub size: u64,
    pub mtime: u64,
}

/// Size and modification time of a local file (ZMODEM sending).
#[tauri::command]
pub async fn local_file_info(path: String) -> AppResult<LocalFileInfo> {
    let md = tokio::fs::metadata(&path).await?;
    if !md.is_file() {
        return Err(AppError::InvalidPath(tr!("{path} n'est pas un fichier", "{path} is not a file")));
    }
    let mtime = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    Ok(LocalFileInfo { size: md.len(), mtime })
}

/// "file", "dir" or "other" (dropped paths: files or folders).
#[tauri::command]
pub async fn local_kind(path: String) -> String {
    match tokio::fs::metadata(&path).await {
        Ok(m) if m.is_dir() => "dir",
        Ok(m) if m.is_file() => "file",
        _ => "other",
    }
    .into()
}

// ---- local explorer (shown next to the remote files in SFTP / FTP tabs)

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tokio::task::spawn_blocking(f).await.map_err(|e| AppError::Conn(e.to_string()))?
}

/// Content of a local folder (the home folder when `path` is empty).
#[tauri::command]
pub async fn local_list(path: String) -> AppResult<crate::localfs::LocalListing> {
    blocking(move || crate::localfs::list(&path)).await
}

#[tauri::command]
pub async fn local_places() -> AppResult<Vec<crate::localfs::LocalPlace>> {
    blocking(|| Ok(crate::localfs::places())).await
}

#[tauri::command]
pub async fn local_mkdir(dir: String, name: String) -> AppResult<String> {
    blocking(move || crate::localfs::mkdir(&dir, &name)).await
}

#[tauri::command]
pub async fn local_rename(path: String, new_name: String) -> AppResult<String> {
    blocking(move || crate::localfs::rename(&path, &new_name)).await
}

/// Moves a local file or folder to the recycle bin.
#[tauri::command]
pub async fn local_trash(path: String) -> AppResult<()> {
    blocking(move || crate::localfs::to_trash(&path)).await
}

/// Opens a local file with the program associated on this computer.
#[tauri::command]
pub async fn local_open(app: AppHandle, path: String) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_path(&path, None::<&str>).map_err(|e| AppError::Conn(tr!("ouverture de {path} : {e}", "opening {path}: {e}")))
}

/// Shows a local file or folder in the file manager of the system.
#[tauri::command]
pub async fn local_reveal(app: AppHandle, path: String) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().reveal_item_in_dir(&path).map_err(|e| AppError::Conn(tr!("{path} : {e}", "{path}: {e}")))
}

/// Reads up to `len` bytes (1 MiB at most) of a local file at `offset`, as base64.
#[tauri::command]
pub async fn local_read_chunk(path: String, offset: u64, len: u32) -> AppResult<String> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let mut f = tokio::fs::File::open(&path).await?;
    f.seek(std::io::SeekFrom::Start(offset)).await?;
    let mut buf = vec![0u8; len.min(1 << 20) as usize];
    let mut n = 0;
    while n < buf.len() {
        let k = f.read(&mut buf[n..]).await?;
        if k == 0 {
            break;
        }
        n += k;
    }
    buf.truncate(n);
    Ok(base64::engine::general_purpose::STANDARD.encode(buf))
}

/// Writes (create = start a new file) or appends base64 bytes to a local file in `dir`
/// (ZMODEM receiving). `name` must be a plain file name; a new file never replaces an
/// existing one (" (1)" is added). Returns the full path.
#[tauri::command]
pub async fn local_write_chunk(dir: String, name: String, data: String, create: bool) -> AppResult<String> {
    use tokio::io::AsyncWriteExt;
    let mut path = sftp::safe_local_join(std::path::Path::new(&dir), &name)?;
    if create && path.exists() {
        // never overwrite: "name (1).ext", "name (2).ext"…
        let p = std::path::Path::new(&name);
        let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        for i in 1.. {
            let cand = sftp::safe_local_join(std::path::Path::new(&dir), &format!("{stem} ({i}){ext}"))?;
            if !cand.exists() {
                path = cand;
                break;
            }
        }
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|e| AppError::Conn(tr!("données invalides : {e}", "invalid data: {e}")))?;
    let mut f = if create {
        tokio::fs::File::create(&path).await?
    } else {
        tokio::fs::OpenOptions::new().append(true).open(&path).await?
    };
    f.write_all(&bytes).await?;
    f.flush().await?;
    Ok(path.to_string_lossy().into_owned())
}

/// Compares two local folders (recursively).
#[tauri::command]
pub async fn dir_compare(left: String, right: String) -> AppResult<crate::dircmp::DirDiff> {
    tokio::task::spawn_blocking(move || crate::dircmp::compare(std::path::Path::new(&left), std::path::Path::new(&right)))
        .await
        .map_err(|e| AppError::Conn(e.to_string()))?
}

/// A local image (terminal background) as a data: URL; 20 MB at most.
#[tauri::command]
pub async fn image_data_url(path: String) -> AppResult<String> {
    let mime = match std::path::Path::new(&path).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("bmp") => "image/bmp",
        Some("svg") => "image/svg+xml",
        _ => return Err(AppError::Config("format d'image non pris en charge (PNG, JPEG, GIF, WebP, BMP, SVG)".into())),
    };
    let len = tokio::fs::metadata(&path).await?.len();
    if len > 20 << 20 {
        return Err(AppError::Config("image trop grande (20 Mo au plus)".into()));
    }
    let bytes = tokio::fs::read(&path).await?;
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}
