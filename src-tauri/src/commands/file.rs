use crate::state::AppState;
use russh::{Channel, ChannelMsg};
use serde::{Deserialize, Serialize};
use tauri::{Emitter, State};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FileEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: u64,
    pub perms: String,
    pub owner: String,
    pub group: String,
}

#[tauri::command]
pub async fn file_list(
    state: State<'_, AppState>,
    session_id: String,
    path: String,
) -> Result<Vec<FileEntry>, String> {
    // NUL is the only record separator that cannot occur in a Unix file name.
    let cmd = format!(
        "find -L {} -mindepth 1 -maxdepth 1 -printf '%Y\\t%s\\t%T@\\t%#m\\t%u\\t%g\\t%f\\0' 2>/dev/null",
        shell_escape(&path)
    );
    match state.ssh_manager.exec_command(&session_id, &cmd).await {
        Ok(out) => Ok(parse_listing(&out, true)),
        Err(_) => {
            let fb = format!("LC_ALL=C ls -la {} 2>/dev/null", shell_escape(&path));
            let out = state.ssh_manager.exec_command(&session_id, &fb).await?;
            Ok(parse_listing(&out, false))
        }
    }
}

fn parse_listing(out: &str, use_find: bool) -> Vec<FileEntry> {
    let mut entries = Vec::new();
    if use_find {
        for line in out.split('\0') {
            if line.is_empty() {
                continue;
            }
            let parts: Vec<&str> = line.splitn(7, '\t').collect();
            if parts.len() < 7 {
                continue;
            }
            let is_dir = parts[0] == "d";
            let size: u64 = parts[1].parse().unwrap_or(0);
            let ts_str = parts[2].split('.').next().unwrap_or("0");
            let modified: u64 = ts_str.parse().unwrap_or(0);
            let perms = parts[3].to_string();
            let owner = parts[4].to_string();
            let group = parts[5].to_string();
            let name = parts[6].to_string();
            entries.push(FileEntry {
                name,
                is_dir,
                size,
                modified,
                perms,
                owner,
                group,
            });
        }
    } else {
        // Parse ls -la fallback output
        // Format: perms links owner group size month day time/year name...
        for line in out.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 9 {
                continue;
            }
            let is_dir = parts[0].starts_with('d');
            let size: u64 = parts[4].parse().unwrap_or(0);
            let modified = 0u64; // can't reliably parse ls date to timestamp
            let perms = parts[0].to_string();
            let owner = parts[2].to_string();
            let group = parts[3].to_string();
            let name = parts[8..].join(" ");
            if name == "." || name == ".." {
                continue;
            }
            entries.push(FileEntry {
                name,
                is_dir,
                size,
                modified,
                perms,
                owner,
                group,
            });
        }
    }

    // Sort: folders first, then case-insensitive A-Z
    entries.sort_by_cached_key(|entry| (!entry.is_dir, entry.name.to_lowercase()));
    entries
}

#[tauri::command]
pub async fn file_mkdir(
    state: State<'_, AppState>,
    session_id: String,
    path: String,
) -> Result<(), String> {
    let cmd = format!("mkdir -p {}", shell_escape(&path));
    state.ssh_manager.exec_command(&session_id, &cmd).await?;
    Ok(())
}

#[tauri::command]
pub async fn file_remove(
    state: State<'_, AppState>,
    session_id: String,
    path: String,
    is_dir: bool,
) -> Result<(), String> {
    ensure_safe_remote_path(&path, "remove")?;
    let cmd = if is_dir {
        format!("rm -rf {}", shell_escape(&path))
    } else {
        format!("rm -f {}", shell_escape(&path))
    };
    state.ssh_manager.exec_command(&session_id, &cmd).await?;
    Ok(())
}

#[tauri::command]
pub async fn file_rename(
    state: State<'_, AppState>,
    session_id: String,
    old_path: String,
    new_path: String,
) -> Result<(), String> {
    ensure_safe_remote_path(&old_path, "rename")?;
    ensure_safe_remote_path(&new_path, "rename")?;
    let cmd = format!("mv {} {}", shell_escape(&old_path), shell_escape(&new_path));
    state.ssh_manager.exec_command(&session_id, &cmd).await?;
    Ok(())
}

#[tauri::command]
pub async fn file_copy(
    state: State<'_, AppState>,
    session_id: String,
    src: String,
    dst: String,
) -> Result<(), String> {
    ensure_safe_remote_path(&src, "copy")?;
    ensure_safe_remote_path(&dst, "copy")?;
    let cmd = format!("cp -r {} {}", shell_escape(&src), shell_escape(&dst));
    state.ssh_manager.exec_command(&session_id, &cmd).await?;
    Ok(())
}

#[tauri::command]
pub async fn file_exists(
    state: State<'_, AppState>,
    session_id: String,
    path: String,
) -> Result<bool, String> {
    let cmd = format!("test -e {} && echo yes || echo no", shell_escape(&path));
    let out = state.ssh_manager.exec_command(&session_id, &cmd).await?;
    Ok(out.trim() == "yes")
}

#[tauri::command]
pub async fn file_read(
    state: State<'_, AppState>,
    app_handle: tauri::AppHandle,
    session_id: String,
    remote_path: String,
) -> Result<Vec<u8>, String> {
    // Get file size for progress reporting (best-effort)
    let stat_cmd = format!(
        "stat -c %s {} 2>/dev/null || echo 0",
        shell_escape(&remote_path)
    );
    let total_bytes: usize = state
        .ssh_manager
        .exec_command(&session_id, &stat_cmd)
        .await
        .unwrap_or_default()
        .trim()
        .parse()
        .unwrap_or(0);

    let cmd = format!("cat {}", shell_escape(&remote_path));
    download(
        &state,
        &app_handle,
        &session_id,
        &remote_path,
        cmd,
        total_bytes,
    )
    .await
}

struct Transfer<'a> {
    app: &'a tauri::AppHandle,
    sid: &'a str,
    path: &'a str,
    operation: &'static str,
    total: usize,
    transferred: usize,
    completed: bool,
    last_event: std::time::Instant,
}

impl<'a> Transfer<'a> {
    fn new(
        app: &'a tauri::AppHandle,
        sid: &'a str,
        path: &'a str,
        operation: &'static str,
        total: usize,
    ) -> Self {
        Self {
            app,
            sid,
            path,
            operation,
            total,
            transferred: 0,
            completed: false,
            last_event: std::time::Instant::now(),
        }
    }

    fn advance(&mut self, count: usize) {
        self.transferred += count;
        if self.last_event.elapsed().as_millis() >= 100 {
            self.emit("progress");
            self.last_event = std::time::Instant::now();
        }
    }

    fn emit(&self, status: &str) {
        let _ = self.app.emit(
            "sftp-progress",
            serde_json::json!({
                "session_id": self.sid, "operation": self.operation, "path": self.path,
                "bytes_transferred": self.transferred, "total_bytes": self.total, "status": status,
            }),
        );
    }

    async fn finish(&mut self, mut ch: Channel<russh::client::Msg>) -> Result<Vec<u8>, String> {
        let mut data = Vec::new();
        let mut status = None;
        loop {
            let msg = tokio::time::timeout(std::time::Duration::from_secs(60), ch.wait())
                .await
                .map_err(|_| "Transfer timed out")?;
            match msg {
                Some(ChannelMsg::Data { data: chunk }) if self.operation == "download" => {
                    self.advance(chunk.len());
                    data.extend_from_slice(&chunk);
                }
                Some(ChannelMsg::ExitStatus { exit_status }) => status = Some(exit_status),
                Some(ChannelMsg::Failure | ChannelMsg::ExitSignal { .. }) => {
                    return Err(format!("Remote {} failed", self.operation))
                }
                Some(ChannelMsg::Close) | None => break,
                _ => {}
            }
        }
        confirm_transfer(self.operation, status)?;
        self.completed = true;
        self.emit("completed");
        Ok(data)
    }
}

fn confirm_transfer(operation: &str, status: Option<u32>) -> Result<(), String> {
    match status {
        Some(0) => Ok(()),
        Some(code) => Err(format!("Remote {operation} exited with code {code}")),
        None => Err(format!(
            "Remote {operation} ended without success confirmation"
        )),
    }
}

impl Drop for Transfer<'_> {
    fn drop(&mut self) {
        if !self.completed {
            self.emit("failed");
        }
    }
}

async fn download(
    state: &AppState,
    app: &tauri::AppHandle,
    sid: &str,
    path: &str,
    cmd: String,
    total: usize,
) -> Result<Vec<u8>, String> {
    let shared = state.ssh_manager.get_session(sid).await?;
    let ch = shared
        .channel_open_session()
        .await
        .map_err(|e| format!("Channel open: {e}"))?;
    ch.exec(true, cmd.as_bytes())
        .await
        .map_err(|e| format!("Exec failed: {e}"))?;
    Transfer::new(app, sid, path, "download", total)
        .finish(ch)
        .await
}

#[tauri::command]
pub async fn file_write(
    state: State<'_, AppState>,
    app_handle: tauri::AppHandle,
    session_id: String,
    remote_path: String,
    data: Vec<u8>,
) -> Result<(), String> {
    upload(
        &state,
        &app_handle,
        &session_id,
        &remote_path,
        data.len(),
        data.as_slice(),
    )
    .await
}

async fn upload(
    state: &AppState,
    app: &tauri::AppHandle,
    sid: &str,
    path: &str,
    total: usize,
    mut input: impl tokio::io::AsyncRead + Unpin + Send,
) -> Result<(), String> {
    use tokio::io::AsyncReadExt;
    ensure_safe_remote_path(path, "upload")?;
    let shared = state.ssh_manager.get_session(sid).await?;
    let ch = shared
        .channel_open_session()
        .await
        .map_err(|e| format!("Channel open: {e}"))?;
    ch.exec(true, format!("cat > {}", shell_escape(path)).as_bytes())
        .await
        .map_err(|e| format!("Exec: {e}"))?;
    let mut transfer = Transfer::new(app, sid, path, "upload", total);
    let mut buffer = vec![0; 32768];
    loop {
        let n = input
            .read(&mut buffer)
            .await
            .map_err(|e| format!("Read: {e}"))?;
        if n == 0 {
            break;
        }
        tokio::time::timeout(std::time::Duration::from_secs(60), ch.data(&buffer[..n]))
            .await
            .map_err(|_| "Upload timed out")?
            .map_err(|e| format!("Write: {e}"))?;
        transfer.advance(n);
    }
    ch.eof().await.map_err(|e| format!("EOF: {e}"))?;
    transfer.finish(ch).await?;
    Ok(())
}

fn shell_escape(s: &str) -> String {
    if s.is_empty() {
        return "''".to_string();
    }
    if s == "/" {
        return "/".to_string();
    }
    // Replace single quotes with '\'' and wrap in single quotes
    let escaped = s.replace('\'', "'\\''");
    format!("'{}'", escaped)
}

fn ensure_safe_remote_path(path: &str, operation: &str) -> Result<(), String> {
    if !path.starts_with('/')
        || path.contains('\0')
        || path.split('/').any(|part| part == "..")
        || !path.split('/').any(|part| !part.is_empty() && part != ".")
    {
        return Err(format!("Refusing to {operation} an ambiguous or root path"));
    }
    Ok(())
}

fn validate_chmod_mode(mode: &str) -> Result<(), String> {
    let m = mode.trim();
    let valid_len = m.len() == 3 || m.len() == 4;
    if valid_len && m.bytes().all(|b| (b'0'..=b'7').contains(&b)) {
        Ok(())
    } else {
        Err("Permissions must be an octal mode like 644 or 0755".to_string())
    }
}

#[tauri::command]
pub async fn file_download_dir(
    state: State<'_, AppState>,
    app_handle: tauri::AppHandle,
    session_id: String,
    remote_path: String,
) -> Result<Vec<u8>, String> {
    let cmd = format!("tar czf - {} 2>/dev/null", shell_escape(&remote_path));
    download(&state, &app_handle, &session_id, &remote_path, cmd, 0).await
}

#[tauri::command]
pub async fn file_chmod(
    state: State<'_, AppState>,
    session_id: String,
    path: String,
    mode: String,
) -> Result<(), String> {
    validate_chmod_mode(&mode)?;
    ensure_safe_remote_path(&path, "chmod")?;
    let cmd = format!("chmod {} {}", mode.trim(), shell_escape(&path));
    state.ssh_manager.exec_command(&session_id, &cmd).await?;
    Ok(())
}

async fn upload_dir(
    state: &crate::state::AppState,
    app_handle: &tauri::AppHandle,
    session_id: &str,
    local_path: &str,
    remote_dir: &str,
) -> Result<(), String> {
    let dir_name = std::path::Path::new(local_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("uploaded_dir");
    let new_remote = if remote_dir == "/" {
        format!("/{}", dir_name)
    } else {
        format!("{}/{}", remote_dir, dir_name)
    };
    let mkdir_cmd = format!("mkdir -p {}", shell_escape(&new_remote));
    state
        .ssh_manager
        .exec_command(session_id, &mkdir_cmd)
        .await?;

    let entries = std::fs::read_dir(local_path).map_err(|e| format!("Cannot read dir: {}", e))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Dir entry error: {}", e))?;
        let path = entry.path();
        let path_str = path.to_str().ok_or("Non-UTF-8 file name")?;
        let kind = entry
            .file_type()
            .map_err(|e| format!("Cannot read file type: {e}"))?;
        if kind.is_dir() {
            Box::pin(upload_dir(
                state,
                app_handle,
                session_id,
                path_str,
                &new_remote,
            ))
            .await?;
        } else if kind.is_file() {
            upload_file_raw(state, app_handle, session_id, path_str, &new_remote).await?;
        } else {
            return Err(format!("Unsupported file type: {path_str}"));
        }
    }
    Ok(())
}

async fn upload_file_raw(
    state: &crate::state::AppState,
    app_handle: &tauri::AppHandle,
    session_id: &str,
    local_path: &str,
    remote_dir: &str,
) -> Result<(), String> {
    let name = std::path::Path::new(local_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("uploaded");
    let remote_path = if remote_dir == "/" {
        format!("/{}", name)
    } else {
        format!("{}/{}", remote_dir, name)
    };
    let file = tokio::fs::File::open(local_path)
        .await
        .map_err(|e| format!("Cannot read: {e}"))?;
    let total = file
        .metadata()
        .await
        .map_err(|e| format!("Cannot stat: {e}"))?
        .len() as usize;
    upload(state, app_handle, session_id, &remote_path, total, file).await
}

#[tauri::command]
pub async fn file_upload_path(
    state: State<'_, AppState>,
    app_handle: tauri::AppHandle,
    session_id: String,
    local_path: String,
    remote_dir: String,
) -> Result<(), String> {
    let meta = tokio::fs::symlink_metadata(&local_path)
        .await
        .map_err(|e| format!("Cannot access: {}", e))?;
    if !meta.is_dir() && !meta.is_file() {
        return Err("Unsupported file type".into());
    }
    let inner = state.inner();
    if meta.is_dir() {
        upload_dir(inner, &app_handle, &session_id, &local_path, &remote_dir).await
    } else {
        upload_file_raw(inner, &app_handle, &session_id, &local_path, &remote_dir).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transfer_requires_remote_success() {
        assert!(confirm_transfer("upload", None).is_err());
        assert!(confirm_transfer("upload", Some(1)).is_err());
        assert!(confirm_transfer("download", Some(0)).is_ok());
    }

    #[test]
    fn listing_preserves_whitespace_and_sorts_directories_first() {
        let entries = parse_listing(
            "f\t9\t12.1\t0644\tu\tg\t a\tb\nc \0d\t0\t1\t0755\tu\tg\tz\0",
            true,
        );
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "z");
        assert_eq!(entries[1].name, " a\tb\nc ");
        assert_eq!(entries[1].modified, 12);
    }

    #[test]
    fn rejects_ambiguous_mutation_targets() {
        for path in ["", "/", "//", "/./", "/dir/..", "relative", "-r", "/a\0b"] {
            assert!(ensure_safe_remote_path(path, "remove").is_err());
        }
        assert!(ensure_safe_remote_path("/a folder/.config", "rename").is_ok());
    }
}
