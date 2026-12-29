use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tauri::Emitter;
use tokio::sync::{mpsc, RwLock};
use tokio::task::JoinHandle;
use tokio::time::{timeout, Duration};

use crate::models::connection::ConnectionProfile;
use crate::ssh::host_key::HostKeyVerificationManager;
use crate::ssh::session::{ExecRequest, SharedSession};

const DEFAULT_EXEC_TIMEOUT: Duration = Duration::from_secs(30);
const PING_COOLDOWN_MS: u64 = 2_000;
const SESSION_NOT_FOUND: &str = "Session not found";

pub struct SshManager {
    sessions: Arc<RwLock<HashMap<String, SshSessionHandle>>>,
    pub host_key_verification: Arc<HostKeyVerificationManager>,
}

pub struct SshSessionHandle {
    stdin_tx: mpsc::UnboundedSender<Vec<u8>>,
    handle: JoinHandle<()>,
    exec_tx: mpsc::Sender<ExecRequest>,
    resize_tx: mpsc::UnboundedSender<(u16, u16)>,
    pub session: SharedSession,
    last_ping_ms: AtomicU64,
}

impl SshManager {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(RwLock::new(HashMap::new())),
            host_key_verification: Arc::new(HostKeyVerificationManager::new()),
        }
    }

    pub async fn connect(
        &self,
        profile: ConnectionProfile,
        app_handle: tauri::AppHandle,
    ) -> Result<String, String> {
        let session_id = uuid::Uuid::new_v4().to_string();

        let _ = app_handle.emit("debug-event", serde_json::json!({
            "session_id": session_id,
            "level": "info",
            "source": "Manager",
            "message": format!("Connecting to {}@{}:{}", profile.username, profile.host, profile.port),
        }));

        let (session, stdout_rx) = crate::ssh::session::SshSession::connect(
            profile,
            app_handle.clone(),
            session_id.clone(),
            self.host_key_verification.clone(),
        )
        .await?;

        let shared = session
            .session_rx
            .await
            .map_err(|_| "SSH session not established".to_string())??;

        let mut sessions = self.sessions.write().await;
        sessions.insert(
            session_id.clone(),
            SshSessionHandle {
                stdin_tx: session.stdin_tx,
                handle: session.handle,
                exec_tx: session.exec_tx,
                resize_tx: session.resize_tx,
                session: shared,
                last_ping_ms: AtomicU64::new(0),
            },
        );
        let session_count = sessions.len();
        drop(sessions);

        let _ = app_handle.emit(
            "debug-event",
            serde_json::json!({
                "session_id": session_id,
                "level": "info",
                "source": "Manager",
                "message": format!("Session registered ({} active)", session_count),
            }),
        );

        let app = app_handle.clone();
        let sid = session_id.clone();
        let registry = Arc::downgrade(&self.sessions);
        tokio::spawn(async move {
            let mut rx = stdout_rx;
            while let Some(data) = rx.recv().await {
                let _ = app.emit(
                    "terminal-data",
                    serde_json::json!({
                        "session_id": sid,
                        "data": data,
                    }),
                );
            }
            if let Some(sessions) = registry.upgrade() {
                if sessions.write().await.remove(&sid).is_some() {
                    let _ = app.emit(
                        "connection-status",
                        serde_json::json!({
                            "session_id": sid, "status": "disconnected"
                        }),
                    );
                }
            }
        });

        Ok(session_id)
    }

    pub async fn disconnect(&self, session_id: &str) -> Result<(), String> {
        let mut sessions = self.sessions.write().await;
        if let Some(handle) = sessions.remove(session_id) {
            handle.handle.abort();
        }
        // Note: disconnect debug events are emitted by session.rs spawn
        Ok(())
    }

    pub async fn write(&self, session_id: &str, data: Vec<u8>) -> Result<(), String> {
        let sessions = self.sessions.read().await;
        let handle = sessions
            .get(session_id)
            .ok_or_else(|| SESSION_NOT_FOUND.to_string())?;
        handle
            .stdin_tx
            .send(data)
            .map_err(|_| "Failed to write to session".to_string())
    }

    pub async fn exec_command(&self, session_id: &str, command: &str) -> Result<String, String> {
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();

        {
            let sessions = self.sessions.read().await;
            let handle = sessions
                .get(session_id)
                .ok_or_else(|| SESSION_NOT_FOUND.to_string())?;
            handle
                .exec_tx
                .try_send((command.to_string(), reply_tx))
                .map_err(|_| "SSH command queue full or closed".to_string())?;
        }

        timeout(DEFAULT_EXEC_TIMEOUT, reply_rx)
            .await
            .map_err(|_| {
                format!(
                    "Exec command timed out after {}s",
                    DEFAULT_EXEC_TIMEOUT.as_secs()
                )
            })?
            .map_err(|_| "Exec command failed".to_string())?
    }

    pub async fn get_session(&self, session_id: &str) -> Result<SharedSession, String> {
        let sessions = self.sessions.read().await;
        sessions
            .get(session_id)
            .map(|h| h.session.clone())
            .ok_or_else(|| SESSION_NOT_FOUND.to_string())
    }

    /// Rate-limited ping gate. Returns Ok(()) if a ping is allowed now,
    /// Err("rate-limited") if the session was pinged less than PING_COOLDOWN_MS ago.
    pub async fn try_claim_ping(&self, session_id: &str) -> Result<(), String> {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let now_ms = START
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_millis() as u64
            + 1;
        let sessions = self.sessions.read().await;
        let handle = sessions
            .get(session_id)
            .ok_or_else(|| SESSION_NOT_FOUND.to_string())?;
        claim_ping(&handle.last_ping_ms, now_ms)
    }

    pub async fn resize(&self, session_id: &str, cols: u16, rows: u16) -> Result<(), String> {
        let sessions = self.sessions.read().await;
        let handle = sessions
            .get(session_id)
            .ok_or_else(|| SESSION_NOT_FOUND.to_string())?;
        handle
            .resize_tx
            .send((cols, rows))
            .map_err(|_| "Failed to send resize command".to_string())
    }
}

fn claim_ping(last: &AtomicU64, now: u64) -> Result<(), String> {
    last.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |prev| {
        (prev == 0 || now.saturating_sub(prev) >= PING_COOLDOWN_MS).then_some(now)
    })
    .map(|_| ())
    .map_err(|_| "rate-limited".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejected_pings_do_not_extend_cooldown() {
        let last = AtomicU64::new(0);
        assert!(claim_ping(&last, 1).is_ok());
        assert!(claim_ping(&last, 2000).is_err());
        assert!(claim_ping(&last, 2001).is_ok());
        assert!(claim_ping(&last, 2001).is_err());
    }
}
