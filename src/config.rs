use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemePref {
    Sistema,
    Claro,
    Oscuro,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ConflictPolicy {
    Preguntar,
    Renombrar,
    Reemplazar,
    Omitir,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub theme: ThemePref,
    pub show_hidden: bool,
    pub show_ext_in_name: bool,
    pub folders_first: bool,
    pub show_preview: bool,
    pub dual: bool,
    pub icon_size: f32,
    pub favorites: Vec<PathBuf>,
    pub last_tabs: Vec<PathBuf>,
    pub custom_terminal: String,
    pub conflict: ConflictPolicy,
    pub confirm_trash: bool,
    pub ui_scale: f32,
    pub checkboxes: bool,
    pub col_ext: bool,
    pub col_type: bool,
    pub col_size: bool,
    pub col_modified: bool,
    pub col_created: bool,
    pub col_perms: bool,
    pub folder_sizes: bool,
}

impl Default for Config {
    fn default() -> Self {
        let mut favorites = Vec::new();
        for d in [
            dirs::desktop_dir(),
            dirs::download_dir(),
            dirs::document_dir(),
            dirs::picture_dir(),
        ]
        .into_iter()
        .flatten()
        {
            if d.exists() {
                favorites.push(d);
            }
        }
        Self {
            theme: ThemePref::Sistema,
            show_hidden: false,
            show_ext_in_name: true,
            folders_first: true,
            show_preview: true,
            dual: false,
            icon_size: 96.0,
            favorites,
            last_tabs: Vec::new(),
            custom_terminal: String::new(),
            conflict: ConflictPolicy::Preguntar,
            confirm_trash: false,
            ui_scale: 1.0,
            checkboxes: true,
            col_ext: true,
            col_type: true,
            col_size: true,
            col_modified: true,
            col_created: false,
            col_perms: false,
            folder_sizes: true,
        }
    }
}

/// Carpeta de configuración: ~/.config/nexo (respeta XDG_CONFIG_HOME)
pub fn app_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("nexo"))
}

/// Versiones anteriores del proyecto guardaban la configuración con otros nombres.
/// La primera vez se mueve esa carpeta para no perder favoritos, pestañas, vistas ni etiquetas.
pub fn migrate_old_config() {
    let (Some(new), Some(base)) = (app_dir(), dirs::config_dir()) else {
        return;
    };
    if new.exists() {
        return;
    }
    for old_name in ["explorador", "explora"] {
        let old = base.join(old_name);
        if !old.is_dir() {
            continue;
        }
        if std::fs::rename(&old, &new).is_err() {
            let _ = std::fs::create_dir_all(&new);
            if let Ok(rd) = std::fs::read_dir(&old) {
                for e in rd.flatten() {
                    let _ = std::fs::copy(e.path(), new.join(e.file_name()));
                }
            }
        }
        return;
    }
}

fn config_path() -> Option<PathBuf> {
    app_dir().map(|d| d.join("config.json"))
}

impl Config {
    pub fn load() -> Self {
        config_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Some(p) = config_path() {
            if let Some(parent) = p.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(s) = serde_json::to_string_pretty(self) {
                let tmp = p.with_extension("json.tmp");
                if std::fs::write(&tmp, s).is_ok() {
                    let _ = std::fs::rename(tmp, p);
                }
            }
        }
    }
}
