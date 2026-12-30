//! Linux desktop entry and icon installation.
//!
//! Writes a `.desktop` launcher and icon for the running executable so
//! Wayland/X11 panels and launchers resolve the app icon by app id `dba`.

use std::path::{Path, PathBuf};

use crate::icon;

/// Platform application data root (`~/.local/share` on Linux).
pub fn data_home() -> PathBuf {
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
        })
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(|home| PathBuf::from(home).join(".local").join("share"))
            })
    };
    base.unwrap_or_else(std::env::temp_dir)
}

pub fn install_linux_desktop_integration() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let icon_png = icon::app_icon_png();
    let data_home = data_home();
    let icon_path = data_home.join("dba").join("dba.png");
    if let Err(err) = write_if_changed(&icon_path, icon_png) {
        eprintln!("DBA: could not write app icon: {err}");
    }
    let hicolor_path = data_home
        .join("icons")
        .join("hicolor")
        .join("256x256")
        .join("apps")
        .join("dba.png");
    let _ = write_if_changed(&hicolor_path, icon_png);

    let exec_path = std::env::current_exe().unwrap_or_else(|_| "dba".into());
    let desktop_path = data_home.join("applications").join("dba.desktop");
    let desktop = format!(
        "[Desktop Entry]\nType=Application\nVersion=1.0\nName=DBA\nGenericName=MySQL Database Admin\nComment=Manage MySQL connections, browse tables and run SQL queries\nExec={}\nIcon={}\nTerminal=false\nCategories=Development;Database;\nStartupWMClass=dba\n",
        desktop_quote(&exec_path.to_string_lossy()),
        icon_path.to_string_lossy()
    );
    if let Err(err) = write_if_changed(&desktop_path, desktop.as_bytes()) {
        eprintln!("DBA: could not write desktop entry: {err}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Ok(metadata) = std::fs::metadata(&desktop_path) {
            let mut permissions = metadata.permissions();
            permissions.set_mode(0o755);
            let _ = std::fs::set_permissions(&desktop_path, permissions);
        }
    }
}

pub fn write_if_changed(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Ok(existing) = std::fs::read(path) {
        if existing == bytes {
            return Ok(());
        }
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("Could not create directory: {err}"))?;
    }
    std::fs::write(path, bytes).map_err(|err| format!("Could not write file: {err}"))
}

pub fn desktop_quote(value: &str) -> String {
    let escaped = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('$', "\\$");
    format!("\"{escaped}\"")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn quotes_desktop_exec_values() {
        assert_eq!(
            desktop_quote(r#"/home/me/$bin/"my app""#),
            r#""/home/me/\$bin/\"my app\"""#
        );
    }

    #[test]
    fn writes_only_when_content_changes() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("dba-desktop-test-{nanos}/file.txt"));
        write_if_changed(&path, b"one").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"one");
        write_if_changed(&path, b"two").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
