//! Saved MySQL connection model and JSON persistence.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_HOST: &str = "127.0.0.1";
pub const DEFAULT_PORT: u16 = 3306;
pub const DEFAULT_USER: &str = "root";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Connection {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    #[serde(default)]
    pub database: String,
}

/// User-editable fields of a connection (everything except the generated id).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectionDraft {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub database: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConnectionStore {
    pub connections: Vec<Connection>,
}

/// Default location of the persisted connection list.
pub fn default_config_path() -> PathBuf {
    if let Some(dirs) = directories::ProjectDirs::from("com", "dbatool", "dba") {
        dirs.config_dir().join("connections.json")
    } else {
        PathBuf::from("connections.json")
    }
}

fn next_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("conn-{nanos:x}-{n:x}")
}

fn normalize(draft: &ConnectionDraft) -> Result<ConnectionDraft, String> {
    let name = draft.name.trim();
    let host = draft.host.trim();
    let user = draft.user.trim();
    let database = draft.database.trim();
    if name.is_empty() {
        return Err("Connection name cannot be empty.".to_string());
    }
    if host.is_empty() {
        return Err("Host cannot be empty.".to_string());
    }
    if draft.port == 0 {
        return Err("Port must be between 1 and 65535.".to_string());
    }
    if user.is_empty() {
        return Err("User cannot be empty.".to_string());
    }
    Ok(ConnectionDraft {
        name: name.to_string(),
        host: host.to_string(),
        port: draft.port,
        user: user.to_string(),
        password: draft.password.clone(),
        database: database.to_string(),
    })
}

impl Connection {
    pub fn draft(&self) -> ConnectionDraft {
        ConnectionDraft {
            name: self.name.clone(),
            host: self.host.clone(),
            port: self.port,
            user: self.user.clone(),
            password: self.password.clone(),
            database: self.database.clone(),
        }
    }

    /// `user@host:port` label for the UI (never includes the password).
    pub fn endpoint(&self) -> String {
        format!("{}@{}:{}", self.user, self.host, self.port)
    }
}

impl ConnectionStore {
    /// Load connections from disk. A missing or unreadable file yields an empty store.
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Could not create config directory: {e}"))?;
            }
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Could not serialize connections: {e}"))?;
        fs::write(path, json).map_err(|e| format!("Could not save connections: {e}"))?;
        restrict_permissions(path);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&Connection> {
        self.connections.iter().find(|c| c.id == id)
    }

    pub fn add(&mut self, draft: &ConnectionDraft) -> Result<Connection, String> {
        let draft = normalize(draft)?;
        let conn = Connection {
            id: next_id(),
            name: draft.name,
            host: draft.host,
            port: draft.port,
            user: draft.user,
            password: draft.password,
            database: draft.database,
        };
        self.connections.push(conn.clone());
        Ok(conn)
    }

    pub fn update(&mut self, id: &str, draft: &ConnectionDraft) -> Result<Connection, String> {
        let draft = normalize(draft)?;
        let conn = self
            .connections
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| "Connection no longer exists.".to_string())?;
        conn.name = draft.name;
        conn.host = draft.host;
        conn.port = draft.port;
        conn.user = draft.user;
        conn.password = draft.password;
        conn.database = draft.database;
        Ok(conn.clone())
    }

    pub fn remove(&mut self, id: &str) -> Option<Connection> {
        let idx = self.connections.iter().position(|c| c.id == id)?;
        Some(self.connections.remove(idx))
    }
}

/// The file stores passwords, so keep it readable only by the current user.
fn restrict_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("dba-model-{tag}-{nanos}.json"))
    }

    fn draft(name: &str) -> ConnectionDraft {
        ConnectionDraft {
            name: name.to_string(),
            host: "db.example.com".to_string(),
            port: 3307,
            user: "admin".to_string(),
            password: "secret".to_string(),
            database: "shop".to_string(),
        }
    }

    #[test]
    fn add_edit_delete_and_persist() {
        let file = temp_path("crud");
        let mut store = ConnectionStore::default();
        let c = store.add(&draft("  Local ")).unwrap();
        assert_eq!(c.name, "Local");
        assert_eq!(c.port, 3307);
        assert_eq!(c.endpoint(), "admin@db.example.com:3307");
        assert_eq!(store.connections.len(), 1);

        let mut edited = draft("Renamed");
        edited.host = "127.0.0.1".to_string();
        edited.database.clear();
        let updated = store.update(&c.id, &edited).unwrap();
        assert_eq!(updated.name, "Renamed");
        assert!(updated.database.is_empty());

        store.save(&file).unwrap();
        let loaded = ConnectionStore::load(&file);
        assert_eq!(loaded, store);

        let removed = store.remove(&c.id).unwrap();
        assert_eq!(removed.id, c.id);
        assert!(store.connections.is_empty());
        let _ = fs::remove_file(&file);
    }

    #[test]
    fn rejects_invalid_fields() {
        let mut store = ConnectionStore::default();
        assert!(store.add(&draft("")).is_err());
        let mut d = draft("Name");
        d.host = "  ".to_string();
        assert!(store.add(&d).is_err());
        let mut d = draft("Name");
        d.port = 0;
        assert!(store.add(&d).is_err());
        let mut d = draft("Name");
        d.user.clear();
        assert!(store.add(&d).is_err());
        assert!(store.update("missing", &draft("Name")).is_err());
    }

    #[test]
    fn missing_file_loads_empty() {
        let missing = temp_path("missing");
        assert_eq!(ConnectionStore::load(&missing), ConnectionStore::default());
    }
}
