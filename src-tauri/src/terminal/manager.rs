use crate::terminal::session::LocalPtySession;
use std::collections::HashMap;
use std::sync::Arc;
use tauri::Emitter;
use tokio::sync::RwLock;
use uuid::Uuid;

pub struct LocalTerminalManager {
    sessions: Arc<RwLock<HashMap<String, LocalPtySession>>>,
}

impl LocalTerminalManager {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub async fn spawn(
        &self,
        app_handle: tauri::AppHandle,
        cols: u16,
        rows: u16,
    ) -> Result<String, String> {
        let session_id = Uuid::new_v4().to_string();

        let (session, relay) =
            LocalPtySession::spawn(app_handle.clone(), session_id.clone(), cols, rows)?;
        self.sessions
            .write()
            .await
            .insert(session_id.clone(), session);
        let registry = Arc::downgrade(&self.sessions);
        let id = session_id.clone();
        tokio::spawn(async move {
            let _ = relay.await;
            if let Some(sessions) = registry.upgrade() {
                let finished = sessions.write().await.remove(&id);
                if let Some(session) = finished {
                    tokio::task::spawn_blocking(move || drop(session));
                }
            }
        });

        let _ = app_handle.emit(
            "connection-status",
            serde_json::json!({ "session_id": session_id, "status": "connected" }),
        );

        Ok(session_id)
    }

    pub async fn write(&self, session_id: &str, data: Vec<u8>) -> Result<(), String> {
        let sessions = self.sessions.read().await;
        let handle = sessions
            .get(session_id)
            .ok_or_else(|| format!("Local terminal session not found: {}", session_id))?;
        handle
            .stdin_tx
            .send(data)
            .map_err(|e| format!("Failed to write to local terminal: {}", e))?;
        Ok(())
    }

    pub async fn resize(&self, session_id: &str, cols: u16, rows: u16) -> Result<(), String> {
        let sessions = self.sessions.read().await;
        let handle = sessions
            .get(session_id)
            .ok_or_else(|| format!("Local terminal session not found: {}", session_id))?;
        handle
            .resize_tx
            .send((cols, rows))
            .map_err(|e| format!("Failed to resize local terminal: {}", e))?;
        Ok(())
    }

    pub async fn kill(&self, session_id: &str) -> Result<(), String> {
        let session = self.sessions.write().await.remove(session_id);
        if let Some(session) = session {
            tokio::task::spawn_blocking(move || drop(session))
                .await
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
