use crate::models::config::AppConfig;
use crate::storage::encrypt;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

pub struct ConfigStore {
    config_path: PathBuf,
    lock: Mutex<()>,
}

impl ConfigStore {
    pub fn new() -> Self {
        let config_dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("eussh");
        std::fs::create_dir_all(&config_dir).ok();
        let config_path = config_dir.join("config.enc.json");
        Self {
            config_path,
            lock: Mutex::new(()),
        }
    }

    fn lock(&self) -> Result<MutexGuard<'_, ()>, String> {
        self.lock
            .lock()
            .map_err(|_| "Config lock poisoned".to_string())
    }

    pub fn load(&self) -> Result<AppConfig, String> {
        let _guard = self.lock()?;
        self.load_unlocked()
    }

    pub fn update<F, T>(&self, f: F) -> Result<T, String>
    where
        F: FnOnce(&mut AppConfig) -> Result<T, String>,
    {
        let _guard = self.lock()?;
        let mut config = self.load_unlocked()?;
        let result = f(&mut config)?;
        self.save_unlocked(&config)?;
        Ok(result)
    }

    fn load_unlocked(&self) -> Result<AppConfig, String> {
        let encrypted = match std::fs::read_to_string(&self.config_path) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(AppConfig::default()),
            Err(e) => return Err(format!("Read error: {e}")),
        };
        let plaintext = encrypt::decrypt_config(&encrypted)?;
        serde_json::from_str(&plaintext).map_err(|e| format!("Parse error: {}", e))
    }

    fn save_unlocked(&self, config: &AppConfig) -> Result<(), String> {
        let plaintext =
            serde_json::to_string_pretty(config).map_err(|e| format!("Serialize error: {}", e))?;
        let encrypted = encrypt::encrypt_config(&plaintext)?;

        replace_file(&self.config_path, encrypted.as_bytes())
            .map_err(|e| format!("Save error: {e}"))
    }
}

pub(crate) fn replace_file(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let mut file = std::fs::File::create_new(&tmp)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_overwrites_and_cleans_up_on_failure() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir(&dir).unwrap();
        let config = dir.join("config");
        replace_file(&config, b"old").unwrap();
        replace_file(&config, b"new").unwrap();
        assert_eq!(std::fs::read(&config).unwrap(), b"new");
        let blocked = dir.join("blocked");
        std::fs::create_dir(&blocked).unwrap();
        assert!(replace_file(&blocked, b"failed").is_err());
        assert!(blocked.is_dir());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
