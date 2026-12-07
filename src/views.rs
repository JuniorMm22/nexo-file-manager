//! Recuerda cómo se ve cada carpeta (vista, orden y agrupación), como el Explorador de Windows.

use crate::fsmodel::{GroupBy, SortKey};
use crate::pane::ViewMode;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct FolderView {
    pub icons: bool,
    pub sort: u8,
    pub asc: bool,
    pub group: u8,
}

const SORTS: [SortKey; 7] = [
    SortKey::Nombre,
    SortKey::Extension,
    SortKey::Tipo,
    SortKey::Tamano,
    SortKey::Modificado,
    SortKey::Creado,
    SortKey::Ubicacion,
];
const GROUPS: [GroupBy; 7] = [
    GroupBy::Ninguno,
    GroupBy::Tipo,
    GroupBy::Extension,
    GroupBy::Fecha,
    GroupBy::Tamano,
    GroupBy::Letra,
    GroupBy::Ubicacion,
];

impl FolderView {
    pub fn new(view: ViewMode, sort: SortKey, asc: bool, group: GroupBy) -> Self {
        FolderView {
            icons: view == ViewMode::Iconos,
            sort: SORTS.iter().position(|s| *s == sort).unwrap_or(0) as u8,
            asc,
            group: GROUPS.iter().position(|g| *g == group).unwrap_or(0) as u8,
        }
    }
    pub fn view(&self) -> ViewMode {
        if self.icons {
            ViewMode::Iconos
        } else {
            ViewMode::Detalles
        }
    }
    pub fn sort(&self) -> SortKey {
        SORTS
            .get(self.sort as usize)
            .copied()
            .unwrap_or(SortKey::Nombre)
    }
    pub fn group(&self) -> GroupBy {
        GROUPS
            .get(self.group as usize)
            .copied()
            .unwrap_or(GroupBy::Ninguno)
    }

    /// Vista por defecto si la carpeta nunca se ha personalizado.
    pub fn default_for(path: &Path) -> Self {
        let media = [dirs::picture_dir(), dirs::video_dir()];
        let icons = media.iter().flatten().any(|d| path.starts_with(d));
        let downloads = dirs::download_dir().map(|d| d == path).unwrap_or(false);
        FolderView {
            icons,
            // Descargas: lo más reciente primero, como en Windows
            sort: if downloads { 4 } else { 0 },
            asc: !downloads,
            group: if downloads { 3 } else { 0 },
        }
    }
}

pub struct ViewStore {
    map: HashMap<PathBuf, FolderView>,
    pub dirty: bool,
}

fn file() -> Option<PathBuf> {
    crate::config::app_dir().map(|d| d.join("carpetas.json"))
}

impl ViewStore {
    pub fn load() -> Self {
        let map = file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        ViewStore { map, dirty: false }
    }

    pub fn get(&self, path: &Path) -> FolderView {
        self.map
            .get(path)
            .copied()
            .unwrap_or_else(|| FolderView::default_for(path))
    }

    pub fn set(&mut self, path: &Path, v: FolderView) {
        if self.get(path) != v {
            if self.map.len() > 3000 {
                self.map.clear();
            }
            self.map.insert(path.to_path_buf(), v);
            self.dirty = true;
        }
    }

    pub fn save(&mut self) {
        if !self.dirty {
            return;
        }
        if let Some(f) = file() {
            if let Some(p) = f.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            if let Ok(s) = serde_json::to_string(&self.map) {
                let _ = std::fs::write(f, s);
            }
        }
        self.dirty = false;
    }
}
