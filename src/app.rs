//! Application state and actions for DBA (MySQL admin tool).

use crate::db;
use crate::model::{
    default_config_path, ConnectionDraft, ConnectionStore, DEFAULT_HOST, DEFAULT_PORT,
    DEFAULT_USER,
};
use crate::icon;
use crate::query::QueryState;
use crate::session::Session;
use crate::settings::{default_settings_path, Settings, Theme};
use crate::ui;
use eframe::egui;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MainTab {
    Data,
    Schema,
    Query,
}

pub enum StatusKind {
    Info,
    Success,
    Error,
}

pub struct StatusMessage {
    pub kind: StatusKind,
    pub text: String,
}

impl StatusMessage {
    pub fn info(text: impl Into<String>) -> Self {
        Self {
            kind: StatusKind::Info,
            text: text.into(),
        }
    }
    pub fn success(text: impl Into<String>) -> Self {
        Self {
            kind: StatusKind::Success,
            text: text.into(),
        }
    }
    pub fn error(text: impl Into<String>) -> Self {
        Self {
            kind: StatusKind::Error,
            text: text.into(),
        }
    }
}

pub struct ConnectionForm {
    pub id: Option<String>,
    pub name: String,
    pub host: String,
    pub port: String,
    pub user: String,
    pub password: String,
    pub database: String,
    pub test_result: Option<Result<String, String>>,
    pub error: Option<String>,
}

/// Convert the editable form fields into a draft, reporting field errors.
pub fn draft_from_form(form: &ConnectionForm) -> Result<ConnectionDraft, String> {
    let host = form.host.trim();
    let user = form.user.trim();
    if host.is_empty() {
        return Err("Host cannot be empty.".to_string());
    }
    if user.is_empty() {
        return Err("User cannot be empty.".to_string());
    }
    let port: u16 = form
        .port
        .trim()
        .parse()
        .map_err(|_| "Port must be a number between 1 and 65535.".to_string())?;
    if port == 0 {
        return Err("Port must be between 1 and 65535.".to_string());
    }
    Ok(ConnectionDraft {
        name: form.name.clone(),
        host: host.to_string(),
        port,
        user: user.to_string(),
        password: form.password.clone(),
        database: form.database.trim().to_string(),
    })
}

pub struct DbaApp {
    pub store: ConnectionStore,
    pub config_path: PathBuf,
    pub settings: Settings,
    pub settings_path: PathBuf,
    pub icon_texture: egui::TextureHandle,
    pub selected_connection: Option<String>,
    pub connection_test: Option<(String, Result<String, String>)>,
    pub form: Option<ConnectionForm>,
    pub pending_delete: Option<String>,
    pub session: Option<Session>,
    pub tab: MainTab,
    pub query: QueryState,
    pub status: StatusMessage,
}

/// Add a broad system font as a fallback so symbols (✓, ▶, ⟳, …) render correctly.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let proportional = [
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ];
    let monospace = [
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
    ];
    if let Some(bytes) = proportional.iter().find_map(|p| std::fs::read(p).ok()) {
        fonts.font_data.insert(
            "system-sans".to_string(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .push("system-sans".to_string());
    }
    if let Some(bytes) = monospace.iter().find_map(|p| std::fs::read(p).ok()) {
        fonts.font_data.insert(
            "system-mono".to_string(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
        fonts
            .families
            .entry(egui::FontFamily::Monospace)
            .or_default()
            .push("system-mono".to_string());
    }
    ctx.set_fonts(fonts);
}

impl DbaApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);
        let config_path = default_config_path();
        let store = ConnectionStore::load(&config_path);
        let settings_path = default_settings_path();
        let settings = Settings::load(&settings_path);
        cc.egui_ctx.set_visuals(settings.theme.visuals());
        let icon_texture = icon::app_icon_texture(&cc.egui_ctx);
        Self {
            store,
            config_path,
            settings,
            settings_path,
            icon_texture,
            selected_connection: None,
            connection_test: None,
            form: None,
            pending_delete: None,
            session: None,
            tab: MainTab::Data,
            query: QueryState::default(),
            status: StatusMessage::info("Ready. Add or open a MySQL connection to begin."),
        }
    }

    pub fn set_theme(&mut self, ctx: &egui::Context, theme: Theme) {
        if self.settings.theme == theme {
            return;
        }
        self.settings.theme = theme;
        ctx.set_visuals(theme.visuals());
        if let Err(e) = self.settings.save(&self.settings_path) {
            self.status = StatusMessage::error(format!("Could not save settings: {e}"));
        }
    }

    pub fn open_new_form(&mut self) {
        self.form = Some(ConnectionForm {
            id: None,
            name: String::new(),
            host: DEFAULT_HOST.to_string(),
            port: DEFAULT_PORT.to_string(),
            user: DEFAULT_USER.to_string(),
            password: String::new(),
            database: String::new(),
            test_result: None,
            error: None,
        });
    }

    pub fn open_edit_form(&mut self, id: &str) {
        let Some(conn) = self.store.get(id).cloned() else {
            return;
        };
        self.form = Some(ConnectionForm {
            id: Some(conn.id),
            name: conn.name,
            host: conn.host,
            port: conn.port.to_string(),
            user: conn.user,
            password: conn.password,
            database: conn.database,
            test_result: None,
            error: None,
        });
    }

    pub fn submit_form(&mut self) {
        let Some(form) = self.form.as_ref() else {
            return;
        };
        let draft = match draft_from_form(form) {
            Ok(draft) => draft,
            Err(e) => {
                if let Some(form) = self.form.as_mut() {
                    form.error = Some(e);
                }
                return;
            }
        };
        let editing_id = form.id.clone();
        let result = match editing_id {
            Some(id) => self.store.update(&id, &draft).map(|_| id),
            None => self.store.add(&draft).map(|c| c.id),
        };
        match result {
            Ok(id) => {
                if let Err(e) = self.store.save(&self.config_path) {
                    if let Some(form) = self.form.as_mut() {
                        form.error = Some(e);
                    }
                    return;
                }
                let saved = self
                    .store
                    .get(&id)
                    .map(|c| c.name.clone())
                    .unwrap_or_default();
                self.selected_connection = Some(id.clone());
                let was_editing = self.form.as_ref().is_some_and(|f| f.id.is_some());
                self.form = None;
                self.status = StatusMessage::success(if was_editing {
                    format!("Connection “{saved}” updated.")
                } else {
                    format!("Connection “{saved}” added.")
                });
                // Editing the connection we are currently using: reconnect so the
                // session reflects the updated settings.
                if self
                    .session
                    .as_ref()
                    .is_some_and(|s| s.connection_id == id)
                {
                    self.connect(&id);
                }
            }
            Err(e) => {
                if let Some(form) = self.form.as_mut() {
                    form.error = Some(e);
                }
            }
        }
    }

    pub fn test_selected(&mut self, id: &str) {
        let Some(conn) = self.store.get(id).cloned() else {
            return;
        };
        let result = db::test_connection(&conn.draft());
        match &result {
            Ok(msg) => self.status = StatusMessage::success(format!("{}: {msg}", conn.name)),
            Err(e) => self.status = StatusMessage::error(format!("{}: {e}", conn.name)),
        }
        self.connection_test = Some((id.to_string(), result));
    }

    pub fn delete_connection(&mut self, id: &str) {
        let removed = self.store.remove(id);
        let Some(removed) = removed else {
            return;
        };
        if let Err(e) = self.store.save(&self.config_path) {
            self.status = StatusMessage::error(e);
            return;
        }
        if self.selected_connection.as_deref() == Some(id) {
            self.selected_connection = None;
        }
        if self.session.as_ref().is_some_and(|s| s.connection_id == id) {
            self.session = None;
        }
        self.status = StatusMessage::success(format!("Connection “{}” deleted.", removed.name));
    }

    pub fn connect(&mut self, id: &str) {
        let Some(conn) = self.store.get(id).cloned() else {
            return;
        };
        match Session::open(&conn) {
            Ok(session) => {
                self.selected_connection = Some(id.to_string());
                self.session = Some(session);
                self.query = QueryState::default();
                self.tab = MainTab::Data;
                self.status = StatusMessage::success(format!(
                    "Connected to “{}” ({}).",
                    conn.name,
                    conn.endpoint()
                ));
            }
            Err(e) => {
                self.session = None;
                self.status = StatusMessage::error(format!(
                    "Could not connect to “{}”: {e}",
                    conn.name
                ));
            }
        }
    }

    pub fn disconnect(&mut self) {
        if let Some(session) = self.session.take() {
            self.status = StatusMessage::info(format!(
                "Disconnected from “{}”.",
                session.connection_name
            ));
        }
    }
}

impl eframe::App for DbaApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        ui::render(self, ui);
    }
}
